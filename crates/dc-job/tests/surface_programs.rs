// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Acceptance 190 (phase 7 functional spec; `docs/specs/phase-7/design.md`,
//! "Slices → 12"): the relief and the lake bed, and the relief again
//! raised to stand above the stock and sunk to reach below it, each
//! with a Surface Rough and a Parallel Surface Finish, export to all six
//! post-processors; every program has passed the safety pass, S23 to
//! S25 among its rules; and each is the committed program byte for
//! byte (`tests/expected/surface/`).
//!
//! The four projects are built here, from what is committed and from
//! arithmetic alone:
//!
//! - **relief**: `tests/fixtures/relief.dcv`, the start screen's example
//!   (a 60 × 60 mm tile on 80 × 80 × 8 mm stock, with its cut-out and
//!   four tabs), with a rough and a finish put before the cut-out;
//! - **relief-raised**, **relief-sunk**: the same with the model 2 mm
//!   higher, standing above the stock top, and 2 mm lower, reaching
//!   below its bottom. Neither stops export: the cut is held to the
//!   stock (S23) and the user is warned;
//! - **lake-bed**: a hollow as a 16-bit picture of heights, 32 × 24
//!   pixels of a polynomial, 60 × 45 mm, from the stock top down 5 mm in
//!   8 mm stock.
//!
//! The tools are the relief example's own *1/4 end mill*, which is the
//! plaque's, and a quarter-inch ball nose with the same feed, plunge
//! rate and spindle speed: no rate is made up here. They are
//! DreamCarve's own projects, sized to nothing but themselves.
//!
//! To write the programs again after a change that is meant to change
//! them, and say why in the commit:
//!
//! ```sh
//! DC_BLESS=1 cargo test -p dc-job --test surface_programs
//! ```

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_import::model::{Gray16, HeightsFile};
use dc_job::model::HeightmapChoice;
use dc_job::{EstimateConfig, Estimates, ProgramSplit, project_from};
use dc_project::test_support::{sample_surface_finish, sample_surface_rough};
use dc_project::{
    InstanceId, Operation, OperationId, PostProcessorRef, Project, SurfaceFinishOp, SurfaceRoughOp,
    Tool, ToolId, ToolKind, Units,
};

use common::{load_dcv, repo_root};

/// The date every program here is written with.
const DATE: &str = "2026-12-01";

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"];

/// The relief example's end mill as a ball nose of the same size, with
/// its feed, plunge rate and spindle speed.
fn ball_nose(end_mill: &Tool) -> Tool {
    Tool {
        id: ToolId::new("t2"),
        name: "1/4 ball nose".into(),
        number: Some(2),
        cutter: ToolKind::BallNose,
        step_down_mm: Some(1.0),
        step_over_fraction: Some(0.25),
        ..end_mill.clone()
    }
}

/// `project` with the ball nose, and a rough and a finish of `target`
/// before whatever it cuts already: the rough with the end mill, leaving
/// half a millimetre; the finish with the ball nose, its passes a
/// quarter of it apart.
fn with_surface_operations(mut project: Project, target: &str) -> Project {
    let end_mill = project
        .tools
        .iter()
        .find(|tool| tool.name == "1/4 end mill")
        .expect("the 1/4 end mill")
        .clone();
    project.tools.push(ball_nose(&end_mill));
    let targets = vec![InstanceId::new(target)];
    let rough = SurfaceRoughOp {
        id: OperationId::new("rough"),
        name: "Rough".into(),
        targets: targets.clone(),
        tool: end_mill.id.clone(),
        leave_radial_mm: 0.5,
        leave_axial_mm: 0.5,
        safe_z_mm: 15.0,
        ..sample_surface_rough()
    };
    let finish = SurfaceFinishOp {
        id: OperationId::new("finish"),
        name: "Finish".into(),
        targets,
        tool: ToolId::new("t2"),
        safe_z_mm: 15.0,
        ..sample_surface_finish()
    };
    project
        .operations
        .insert(0, Operation::SurfaceFinish(finish));
    project.operations.insert(0, Operation::SurfaceRough(rough));
    project
}

/// The relief example with its two surface operations, its model moved
/// up by `lift_mm`.
fn relief(lift_mm: f64) -> Project {
    let example = load_dcv(&repo_root().join("tests/fixtures/relief.dcv"));
    let target = example.instances[0].id.as_str().to_owned();
    let mut project = with_surface_operations(example, &target);
    let instance = &mut project.instances[0];
    instance.z_top_mm = instance.z_top_mm.map(|z| z + lift_mm);
    instance.z_bottom_mm = instance.z_bottom_mm.map(|z| z + lift_mm);
    project
}

/// The lake bed: a hollow whose depth is `(1 − u²)(1 − v²)` of 5 mm,
/// `u` and `v` from −1 to 1 across the picture, so its rim is at the
/// stock top and its middle 5 mm down. Whole numbers of a polynomial:
/// every machine makes the same picture.
fn lake_bed() -> Project {
    let (width_px, height_px) = (32_u32, 24_u32);
    let mut samples = Vec::new();
    for j in 0..height_px {
        for i in 0..width_px {
            let across = |k: u32, n: u32| 2.0 * f64::from(k) / f64::from(n - 1) - 1.0;
            let (u, v) = (across(i, width_px), across(j, height_px));
            let depth = (1.0 - u * u) * (1.0 - v * v);
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "from 0 to 65535"
            )]
            samples.push(((1.0 - depth) * 65535.0).round() as u16);
        }
    }
    let file = HeightsFile {
        picture: Gray16 {
            width_px,
            height_px,
            samples,
        },
        value_range: None,
        notes: Vec::new(),
    };
    let choice = HeightmapChoice {
        name: "lake bed".into(),
        width_mm: 60.0,
        height_mm: None,
        top_mm: 0.0,
        depth_mm: 5.0,
        inverted: false,
        gamma: 1.0,
        smoothing_px: 0.0,
    };
    let mut project = project_from::heightmap(
        &file,
        &choice,
        None,
        PostProcessorRef::latest("grblhal").expect("a bundled post"),
        Units::Mm,
    )
    .expect("the lake bed makes a project");
    // 3 mm of stock under the bed's lowest point.
    project.stock.thickness_mm = Some(8.0);
    let instance = &mut project.instances[0];
    instance.z_top_mm = Some(8.0);
    instance.z_bottom_mm = Some(3.0);
    let example = load_dcv(&repo_root().join("tests/fixtures/relief.dcv"));
    project.heights = example.heights.clone();
    project.tools = example.tools.clone();
    let target = project.instances[0].id.as_str().to_owned();
    with_surface_operations(project, &target)
}

/// The four projects of acceptance 190, by the name their programs are
/// filed under.
fn fixtures() -> Vec<(&'static str, Project)> {
    vec![
        ("relief", relief(0.0)),
        ("relief-raised", relief(2.0)),
        ("relief-sunk", relief(-2.0)),
        ("lake-bed", lake_bed()),
    ]
}

/// The lake bed's rough clears every level its cutter fits at, down to
/// the bed. The stock is 8 mm, the hollow 5 mm deep, and the end mill
/// leaves half a millimetre. With its own 4 mm step-down the levels are
/// 4 mm and the floor at 3.5 mm above the stock's bottom, and the
/// hollow is wide enough for the 6.35 mm cutter at the first alone (at
/// the floor it is a point): the committed programs' one level. In
/// steps of 2 mm they are 6, 4 and 3.5 mm, the hollow 42 × 32 mm where
/// the first must keep above it and 19 × 14 mm at the second, and both
/// are cut. The second was not, from 2026-12-02 to 2026-12-06: the
/// margin that continues at the picture's edge is in every level's
/// section, and weighed with the picture's own it made the first
/// level's section "the whole outline", under which nothing is cut
/// (the lake quick start's rough was one level of three).
#[test]
fn the_lake_beds_rough_reaches_every_level() {
    let project = lake_bed();
    let rough = project
        .operations
        .iter()
        .find_map(|op| match op {
            Operation::SurfaceRough(rough) => Some(rough),
            _ => None,
        })
        .expect("the rough");
    let levels = |rough: &SurfaceRoughOp| {
        let (toolpath, warnings) =
            dc_cam::generate_surface_rough(&project, rough).expect("it cuts");
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut levels: Vec<f64> = toolpath
            .moves
            .windows(2)
            .filter(|pair| {
                pair[1].feed_mm_min.is_some() && (pair[0].to.z - pair[1].to.z).abs() < 1e-9
            })
            .map(|pair| (pair[1].to.z * 1e6).round() / 1e6)
            .collect();
        levels.sort_by(f64::total_cmp);
        levels.dedup();
        levels
    };
    assert_eq!(levels(rough), [4.0], "its own 4 mm step-down");
    let finer = SurfaceRoughOp {
        step_down_mm: Some(2.0),
        ..rough.clone()
    };
    assert_eq!(levels(&finer), [4.0, 6.0], "in steps of 2 mm");
}

/// Each project is one a user could have: it validates with no error,
/// and what it warns of is the model's place in the stock.
#[test]
fn the_fixtures_are_projects_a_user_could_have() {
    for (name, project) in fixtures() {
        let problems = dc_project::validate(&project);
        let errors: Vec<_> = problems.iter().filter(|p| p.is_error()).collect();
        assert!(errors.is_empty(), "{name}: {errors:?}");
        let saved = dc_project::save(&project).expect("it saves");
        let loaded = dc_project::load(saved.as_bytes()).expect("it loads");
        assert_eq!(loaded.project, project, "{name} survives its file");
    }
}

/// Acceptance 190: every fixture exports on every post-processor, in
/// the programs the post-processor's own tool change splits it into
/// (and, on two of them, in a program a tool); nothing is refused; and
/// each program is its committed file byte for byte. The estimate counts every
/// program's cutting, and the relief's stays inside the stock whatever
/// its model's height (S23).
#[test]
fn surface_programs_are_the_committed_ones() {
    let dir = repo_root().join("crates/dc-job/tests/expected/surface");
    let bless = std::env::var_os("DC_BLESS").is_some();
    let mut expected_files = std::collections::BTreeSet::new();
    for (name, project) in fixtures() {
        for post in POSTS {
            let mut project = project.clone();
            project.post_processor = PostProcessorRef::latest(post).expect("a bundled post");
            // The other split, where the post-processor has one: a program
            // a tool on one that changes tools in a program.
            if post == "grblhal" || post == "linuxcnc" {
                let built = dc_job::build(&project, ProgramSplit::ProgramPerTool, DATE);
                assert!(
                    built.findings.errors.is_empty(),
                    "{name} on {post}, a program a tool: {:?}",
                    built.findings.errors
                );
            }
            let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
            assert!(
                built.findings.errors.is_empty(),
                "{name} on {post}: {:?}",
                built.findings.errors
            );
            assert!(!built.programs.is_empty(), "{name} on {post}: no program");
            let estimates = Estimates::new(&project, &built.programs, EstimateConfig::default());
            for (k, program) in built.programs.iter().enumerate() {
                let estimate = estimates
                    .estimate(k)
                    .unwrap_or_else(|| panic!("{name} on {post}: program {k} has no estimate"));
                // The lake bed's rough is one level, 170 mm² of its
                // hollow: its rim is at the stock top and the margin
                // round the picture stands at the rim (the maintainer's
                // decision of 2026-12-02), so 35 mm of path.
                assert!(
                    estimate.feed_s > 1.0 && estimate.feed_mm > 30.0,
                    "{name} on {post}, program {k}: {estimate:?}"
                );
                // S23, read from what was written: the deepest cut is in
                // the stock (the cut-out goes its 0.2 mm through).
                let deepest = program.extents.z.expect("the program moves in Z").min;
                let through = if program.extents.units == Units::Mm {
                    -8.2
                } else {
                    -8.2 / 25.4
                };
                assert!(deepest >= through - 1e-9, "{name} on {post}: Z {deepest}");

                let file = format!("{name}-{post}-{}.{}", k + 1, program.extension);
                let path = dir.join(&file);
                if bless {
                    std::fs::create_dir_all(&dir).expect("the directory");
                    std::fs::write(&path, &program.text).expect("written");
                }
                let committed = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}; run with DC_BLESS=1", path.display()));
                assert!(
                    committed == program.text,
                    "{name} on {post}: program {} is not tests/expected/surface/{file}; \
                     if the change is meant, run with DC_BLESS=1",
                    k + 1
                );
                expected_files.insert(file);
            }
        }
    }
    // No committed program is left that nothing writes.
    let on_disk: std::collections::BTreeSet<String> = std::fs::read_dir(&dir)
        .expect("tests/expected/surface")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|file| file != "README.md")
        .collect();
    assert_eq!(on_disk, expected_files);
}
