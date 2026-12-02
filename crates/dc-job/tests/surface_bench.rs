// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Size and speed (phase 7, `docs/specs/phase-7/design.md`, "Slices →
//! 21" and "Test plan → Size"): how long each surface strategy takes on
//! the two test parts as they would be cut, how many moves it makes and
//! how large a program it writes, and acceptance 188's large heightmap
//! inside its budget.
//!
//! Every test here is ignored: each takes from seconds to minutes and
//! prints a table for the worklog. Run them by hand, in the tests'
//! build and in a plain one:
//!
//! ```sh
//! cargo test -p dc-job --test surface_bench -- --ignored --nocapture
//! cargo test --profile dev -p dc-job --test surface_bench -- --ignored --nocapture
//! ```
//!
//! `DC_BENCH=relief/parallel,lake/` runs only the cases named, or of
//! a part named with its slash, one case a process, so `/usr/bin/time -l` reads a case's
//! peak memory.
//!
//! The parts are made here, from arithmetic alone, to the test parts'
//! sizes (functional spec, "Test part"): a 150 × 100 mm relief with
//! 10 mm of relief as a mesh of about 500 000 triangles; a 200 × 150 mm
//! lake bed 12 mm deep as an 800 × 600 picture; a field of 48 mushrooms
//! of about a million triangles, whose caps overhang their stems, for a
//! rough's shadows and its budget of corners; and acceptance 188's
//! 4000 × 4000 picture over 300 mm. The tools are the book's quick
//! starts' own 1/4 in end mill and 1/8 in ball nose, with their feeds.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test code reports failure by panicking; the counts are small"
)]

mod parts;

use std::time::Instant;

use dc_import::model::{Gray16, HeightsFile, MeshBody, MeshFile, RawMesh};
use dc_job::model::{HeightmapChoice, MeshChoice};
use dc_job::{ProgramSplit, project_from};
use dc_project::test_support::{sample_surface_finish, sample_surface_rough};
use dc_project::{
    Cleanup, FinishDirection, FinishStrategy, InstanceId, MeshUnits, Operation, OperationId,
    PostProcessorRef, Project, SurfaceFinishOp, SurfaceRoughOp, Tool, ToolId, ToolKind, Units,
    UpAxis,
};

/// The date every program here is written with.
const DATE: &str = "2026-12-02";

/// The relief test part's scallop height, mm (functional spec, "Test
/// part").
const SCALLOP_MM: f64 = 0.05;

/// The book's quick starts' end mill (`docs/book/src/quick-start/
/// relief.md`), `t1`.
fn end_mill() -> Tool {
    Tool {
        id: ToolId::new("t1"),
        name: "1/4 end mill".into(),
        vendor: None,
        product_id: None,
        number: Some(1),
        cutter: ToolKind::EndMill,
        diameter_mm: 6.35,
        flutes: 2,
        feed_mm_min: Some(1500.0),
        plunge_mm_min: Some(500.0),
        rpm: Some(18000),
        step_down_mm: Some(2.0),
        step_over_fraction: Some(0.4),
    }
}

/// The book's quick starts' ball nose, `t2`.
fn ball_nose() -> Tool {
    Tool {
        id: ToolId::new("t2"),
        name: "1/8 ball nose".into(),
        number: Some(2),
        cutter: ToolKind::BallNose,
        diameter_mm: 3.175,
        feed_mm_min: Some(1000.0),
        plunge_mm_min: Some(300.0),
        step_down_mm: Some(1.5),
        step_over_fraction: Some(0.1),
        ..end_mill()
    }
}

/// A closed mesh of the height field `top` over `width_mm` ×
/// `depth_mm`, `step_mm` apart: its top two triangles a square, four
/// walls down to Z = 0 and an underside fanned from the middle, wound
/// counter-clockwise from outside.
fn height_field_mesh(
    width_mm: f32,
    depth_mm: f32,
    step_mm: f32,
    top: &dyn Fn(f32, f32) -> f32,
) -> RawMesh {
    let (nx, ny) = (
        (width_mm / step_mm).round() as u32,
        (depth_mm / step_mm).round() as u32,
    );
    let at = |i: u32, j: u32| j * (nx + 1) + i;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (
                width_mm * i as f32 / nx as f32,
                depth_mm * j as f32 / ny as f32,
            );
            positions.push([x, y, top(x, y)]);
        }
    }
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    let mut rim: Vec<u32> = Vec::new();
    rim.extend((0..nx).map(|i| at(i, 0)));
    rim.extend((0..ny).map(|j| at(nx, j)));
    rim.extend((0..nx).map(|i| at(nx - i, ny)));
    rim.extend((0..ny).map(|j| at(0, ny - j)));
    let first_floor = u32::try_from(positions.len()).unwrap();
    for &top in &rim {
        let [x, y, _] = positions[top as usize];
        positions.push([x, y, 0.0]);
    }
    let middle = u32::try_from(positions.len()).unwrap();
    positions.push([width_mm / 2.0, depth_mm / 2.0, 0.0]);
    let count = u32::try_from(rim.len()).unwrap();
    for k in 0..count {
        let next = (k + 1) % count;
        let (top, top_next) = (rim[k as usize], rim[next as usize]);
        let (floor, floor_next) = (first_floor + k, first_floor + next);
        triangles.push([floor, floor_next, top_next]);
        triangles.push([floor, top_next, top]);
        triangles.push([middle, floor_next, floor]);
    }
    RawMesh::new(positions, triangles).expect("a mesh")
}

/// The relief test part: 150 × 100 mm, a 2 mm plate and 10 mm of relief
/// over it, a pillow with steep-sided bosses and a ripple, 0.25 mm
/// squares: 480 000 triangles on top.
fn relief_mesh() -> RawMesh {
    let bosses: [(f32, f32, f32, f32); 5] = [
        (40.0, 35.0, 14.0, 4.0),
        (110.0, 35.0, 14.0, 4.0),
        (75.0, 50.0, 18.0, 3.0),
        (40.0, 70.0, 10.0, 3.5),
        (110.0, 70.0, 10.0, 3.5),
    ];
    let top = move |x: f32, y: f32| {
        let (u, v) = (2.0 * x / 150.0 - 1.0, 2.0 * y / 100.0 - 1.0);
        let pillow = (1.0 - u * u) * (1.0 - v * v);
        let mut z = 2.0 + 5.0 * pillow;
        for (cx, cy, r, h) in bosses {
            let d = ((x - cx).hypot(y - cy) / r).powi(6);
            z += h / (1.0 + d);
        }
        z += 0.4 * pillow * (x / 3.0).sin() * (y / 4.0).cos();
        z.min(12.0)
    };
    height_field_mesh(150.0, 100.0, 0.25, &top)
}

/// A mushroom as a surface of revolution about `(cx, cy)`: a stem of
/// radius 2 mm from 0 to 5 mm, a flat underside out to its cap's 7 mm,
/// and a domed cap to 9 mm, with `segments` round and `cap_points` up
/// the dome. Closed, wound counter-clockwise from outside.
fn add_mushroom(
    positions: &mut Vec<[f32; 3]>,
    triangles: &mut Vec<[u32; 3]>,
    (cx, cy): (f32, f32),
    segments: u32,
    cap_points: u32,
) {
    // The profile from the underside's middle out, up and back to the
    // top's middle, (r, z).
    let mut profile: Vec<(f32, f32)> = vec![(0.0, 0.0), (2.0, 0.0), (2.0, 5.0), (7.0, 5.0)];
    for k in 0..=cap_points {
        let a = std::f32::consts::FRAC_PI_2 * k as f32 / cap_points as f32;
        profile.push((7.0 * a.cos(), 5.0 + 4.0 * a.sin()));
    }
    // Rings between the two poles.
    let rings = &profile[1..profile.len() - 1];
    let bottom = u32::try_from(positions.len()).unwrap();
    positions.push([cx, cy, profile[0].1]);
    let first = bottom + 1;
    for &(r, z) in rings {
        for s in 0..segments {
            let a = std::f32::consts::TAU * s as f32 / segments as f32;
            positions.push([cx + r * a.cos(), cy + r * a.sin(), z]);
        }
    }
    let top = u32::try_from(positions.len()).unwrap();
    positions.push([cx, cy, profile[profile.len() - 1].1]);
    let ring = |i: u32, s: u32| first + i * segments + (s % segments);
    let n = u32::try_from(rings.len()).unwrap();
    for s in 0..segments {
        triangles.push([bottom, ring(0, s + 1), ring(0, s)]);
        for i in 0..n - 1 {
            let (a, b, c, d) = (
                ring(i, s),
                ring(i, s + 1),
                ring(i + 1, s + 1),
                ring(i + 1, s),
            );
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
        triangles.push([ring(n - 1, s), ring(n - 1, s + 1), top]);
    }
}

/// 48 mushrooms, 8 × 6 over 150 × 100 mm: about a million triangles.
fn mushroom_field() -> RawMesh {
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    for j in 0..6 {
        for i in 0..8 {
            let at = (9.0 + 18.75 * i as f32, 8.5 + 16.6 * j as f32);
            add_mushroom(&mut positions, &mut triangles, at, 160, 60);
        }
    }
    RawMesh::new(positions, triangles).expect("a mesh")
}

/// A lake bed's depth at `(u, v)`, each 0 to 1 across the picture: 0 at
/// the shore, 1 at the deepest, a basin with a shelf, an island and a
/// rippled floor.
fn lake_depth(u: f64, v: f64) -> f64 {
    let (x, y) = (2.0 * u - 1.0, 2.0 * v - 1.0);
    let basin = ((1.0 - x * x) * (1.0 - y * y)).max(0.0);
    let shelf = (basin * 1.6).min(1.0);
    let island = (-((x - 0.3).powi(2) + (y + 0.2).powi(2)) / 0.02).exp();
    let ripple = 0.04 * (x * 23.0).sin() * (y * 17.0).cos();
    (0.75 * shelf + 0.25 * basin + ripple * basin - 0.9 * island * basin).clamp(0.0, 1.0)
}

/// A `width_px` × `height_px` picture of [`lake_depth`], black the
/// deepest.
fn lake_picture(width_px: u32, height_px: u32) -> HeightsFile {
    let mut samples = Vec::with_capacity((width_px * height_px) as usize);
    for j in 0..height_px {
        for i in 0..width_px {
            let depth = lake_depth(
                f64::from(i) / f64::from(width_px - 1),
                f64::from(j) / f64::from(height_px - 1),
            );
            samples.push(((1.0 - depth) * 65535.0).round() as u16);
        }
    }
    HeightsFile {
        picture: Gray16 {
            width_px,
            height_px,
            samples,
        },
        value_range: None,
        notes: Vec::new(),
    }
}

fn mesh_project(name: &str, mesh: RawMesh) -> Project {
    let file = MeshFile {
        bodies: vec![MeshBody {
            name: None,
            mesh_f32: mesh,
            placement: None,
        }],
        units: None,
        notes: Vec::new(),
    };
    let choice = MeshChoice {
        name: name.into(),
        units: Some(MeshUnits::Mm),
        up: UpAxis::Z,
        flipped: false,
    };
    project_from::mesh(
        &file,
        &choice,
        None,
        PostProcessorRef::latest("grblhal").expect("a bundled post"),
        Units::Mm,
    )
    .expect("a project")
}

fn heightmap_project(name: &str, file: &HeightsFile, width_mm: f64, black_at_mm: f64) -> Project {
    let choice = HeightmapChoice {
        name: name.into(),
        width_mm,
        height_mm: None,
        white_at_mm: 0.0,
        black_at_mm,
        gamma: 1.0,
        smoothing_px: 0.0,
    };
    project_from::heightmap(
        file,
        &choice,
        None,
        PostProcessorRef::latest("grblhal").expect("a bundled post"),
        Units::Mm,
    )
    .expect("a project")
}

fn targets(project: &Project) -> Vec<InstanceId> {
    project.instances.iter().map(|i| i.id.clone()).collect()
}

/// A Surface Rough of every model with the end mill, leaving 0.3 mm.
fn rough(project: &Project) -> SurfaceRoughOp {
    SurfaceRoughOp {
        id: OperationId::new("rough"),
        name: "Rough".into(),
        targets: targets(project),
        tool: ToolId::new("t1"),
        step_down_mm: None,
        leave_radial_mm: 0.3,
        leave_axial_mm: 0.3,
        safe_z_mm: 5.0,
        ..sample_surface_rough()
    }
}

/// A Surface Finish of every model with the ball nose at `scallop_mm`.
fn finish(project: &Project, strategy: FinishStrategy, scallop_mm: f64) -> SurfaceFinishOp {
    SurfaceFinishOp {
        id: OperationId::new("finish"),
        name: "Finish".into(),
        targets: targets(project),
        tool: ToolId::new("t2"),
        strategy,
        scallop_height_mm: Some(scallop_mm),
        direction: match strategy {
            FinishStrategy::Parallel => FinishDirection::BothWays,
            _ => FinishDirection::Climb,
        },
        safe_z_mm: 5.0,
        ..sample_surface_finish()
    }
}

/// One case: a part and the operations to cut it with, of which the
/// last is the one measured.
struct Case {
    name: String,
    project: Project,
}

/// `part` with its tools, and the cases of it: the rough; each finish
/// strategy; and Parallel again with the cleanup after the rough.
fn cases(part: &str, base: &Project) -> Vec<Case> {
    let mut base = base.clone();
    base.tools = vec![end_mill(), ball_nose()];
    base.operations.clear();
    let with = |ops: Vec<Operation>| {
        let mut project = base.clone();
        project.operations = ops;
        project
    };
    let mut out = vec![Case {
        name: format!("{part}/rough"),
        project: with(vec![Operation::SurfaceRough(rough(&base))]),
    }];
    for (what, strategy) in [
        ("parallel", FinishStrategy::Parallel),
        ("waterline", FinishStrategy::Waterline),
        ("constant-scallop", FinishStrategy::ConstantScallop),
    ] {
        out.push(Case {
            name: format!("{part}/{what}"),
            project: with(vec![Operation::SurfaceFinish(finish(
                &base, strategy, SCALLOP_MM,
            ))]),
        });
    }
    let cleaned = SurfaceFinishOp {
        cleanup: Some(Cleanup {
            walls: true,
            floors: false,
        }),
        ..finish(&base, FinishStrategy::Parallel, SCALLOP_MM)
    };
    out.push(Case {
        name: format!("{part}/parallel+cleanup"),
        project: with(vec![
            Operation::SurfaceRough(rough(&base)),
            Operation::SurfaceFinish(cleaned),
        ]),
    });
    out
}

fn wanted(name: &str) -> bool {
    std::env::var("DC_BENCH").map_or(true, |filter| {
        filter
            .split(',')
            .any(|f| name == f || (f.ends_with('/') && name.starts_with(f)))
    })
}

/// What one case measured.
#[derive(Debug)]
struct Measured {
    generate_s: f64,
    build_s: f64,
    moves: usize,
    cutting: usize,
    bytes: usize,
    warnings: Vec<String>,
    errors: Vec<String>,
}

/// Generates the last operation of `project` as the app does, then
/// builds the whole project for grblHAL as `export` does.
fn measure(name: &str, project: &Project) -> Measured {
    let op = project
        .operations
        .last()
        .expect("an operation")
        .id()
        .clone();
    let started = Instant::now();
    let generated = dc_job::generate_operation(project, &op);
    let generate_s = started.elapsed().as_secs_f64();
    let moves: usize = generated.runs.iter().map(|r| r.toolpath.moves.len()).sum();
    let cutting = generated
        .runs
        .iter()
        .map(|r| r.toolpath.moves.iter().filter(|m| m.is_cut()).count())
        .sum();
    let warnings = generated
        .findings
        .warnings
        .iter()
        .map(|w| w.message.clone())
        .collect();
    let mut errors: Vec<String> = generated
        .findings
        .errors
        .iter()
        .map(|e| e.message.clone())
        .collect();
    // `DC_BENCH_GENERATE_ONLY` leaves the export out, for a slow build.
    let (build_s, bytes) = if std::env::var_os("DC_BENCH_GENERATE_ONLY").is_some() {
        (f64::NAN, 0)
    } else {
        let started = Instant::now();
        let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
        errors.extend(built.findings.errors.iter().map(|e| e.message.clone()));
        // `DC_BENCH_WRITE=<folder>` keeps the programs, to look at.
        if let Some(folder) = std::env::var_os("DC_BENCH_WRITE") {
            for (k, program) in built.programs.iter().enumerate() {
                let file = format!("{}-{}.nc", name.replace('/', "-"), k + 1);
                std::fs::write(std::path::Path::new(&folder).join(file), &program.text)
                    .expect("written");
            }
        }
        (
            started.elapsed().as_secs_f64(),
            built.programs.iter().map(|p| p.text.len()).sum(),
        )
    };
    Measured {
        generate_s,
        build_s,
        moves,
        cutting,
        bytes,
        warnings,
        errors,
    }
}

fn run(part: &str, make: &dyn Fn() -> Project) {
    let cases: Vec<String> = [
        "rough",
        "parallel",
        "waterline",
        "constant-scallop",
        "parallel+cleanup",
    ]
    .iter()
    .map(|s| format!("{part}/{s}"))
    .collect();
    if !cases.iter().any(|c| wanted(c)) {
        return;
    }
    let started = Instant::now();
    let base = make();
    eprintln!(
        "BENCH {part}: made in {:.2} s",
        started.elapsed().as_secs_f64()
    );
    for case in self::cases(part, &base) {
        if !wanted(&case.name) {
            continue;
        }
        let m = measure(&case.name, &case.project);
        eprintln!(
            "BENCH | {} | generate {:.2} s | build {:.2} s | {} moves ({} cutting) | {} bytes | warnings {:?} | errors {:?}",
            case.name, m.generate_s, m.build_s, m.moves, m.cutting, m.bytes, m.warnings, m.errors
        );
    }
}

/// The relief test part, each strategy.
#[test]
#[ignore = "a benchmark: prints times for the worklog; run by hand"]
fn relief_test_part_by_strategy() {
    run("relief", &|| mesh_project("relief", relief_mesh()));
}

/// The lake bed test part, each strategy.
#[test]
#[ignore = "a benchmark: prints times for the worklog; run by hand"]
fn lake_test_part_by_strategy() {
    run("lake", &|| {
        heightmap_project("lake", &lake_picture(800, 600), 200.0, 12.0)
    });
}

/// A dense mesh with undersides: the rough's shadows and its budget of
/// corners.
#[test]
#[ignore = "a benchmark: prints times for the worklog; run by hand"]
fn mushroom_field_by_strategy() {
    run("mushrooms", &|| mesh_project("mushrooms", mushroom_field()));
}

/// Acceptance 188: a 4000 × 4000 heightmap over 300 mm generates a
/// Parallel finish with the book's ball nose at the book's 0.02 mm
/// scallop, warns that it is sampled more coarsely, naming both cell
/// sizes, and takes less than the design's 60 s.
#[test]
#[ignore = "acceptance 188's budget, 60 s on the CI runner; run by hand"]
fn a_4000_square_heightmap_generates_in_budget() {
    let started = Instant::now();
    let mut project = heightmap_project("large", &lake_picture(4000, 4000), 300.0, 12.0);
    let made_s = started.elapsed().as_secs_f64();
    project.tools = vec![end_mill(), ball_nose()];
    project.operations = vec![Operation::SurfaceFinish(finish(
        &project,
        FinishStrategy::Parallel,
        0.02,
    ))];
    let started = Instant::now();
    let generated = dc_job::generate_operation(&project, &OperationId::new("finish"));
    let generate_s = started.elapsed().as_secs_f64();
    assert!(
        generated.findings.errors.is_empty(),
        "{:?}",
        generated.findings.errors
    );
    let moves: usize = generated.runs.iter().map(|r| r.toolpath.moves.len()).sum();
    eprintln!(
        "BENCH | large/parallel | made {made_s:.2} s | generate {generate_s:.2} s | {moves} moves | {:?}",
        generated
            .findings
            .warnings
            .iter()
            .map(|w| &w.message)
            .collect::<Vec<_>>()
    );
    let reduced = generated
        .findings
        .warnings
        .iter()
        .find(|w| w.code.as_deref() == Some("surface_sampling_reduced"))
        .expect("the coarser sampling is warned of");
    assert!(
        reduced.message.contains("0.126") && reduced.message.contains("0.15"),
        "{}",
        reduced.message
    );
    assert!(moves > 1000, "{moves}");
    assert!(generate_s < 60.0, "{generate_s:.1} s");
}

/// The parts are made alike in every build and on every platform, so a
/// row of the benchmark is the same program in a plain build and in the
/// tests' (`parts`): the series agree with the standard library's
/// functions, and the parts' numbers are these, bit for bit. Before
/// they were made from the series, the mushroom field came out 158 of
/// its numbers a bit apart in the two builds, and its Parallel finish
/// two moves apart.
#[test]
fn the_parts_are_the_same_on_every_build() {
    parts::check_series();
    let lake = lake_picture(800, 600);
    let lake_digest = lake
        .picture
        .samples
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, s| {
            s.to_le_bytes()
                .iter()
                .fold(h, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
        });
    let digests = (
        parts::digest(relief_mesh().positions()),
        parts::digest(mushroom_field().positions()),
        lake_digest,
    );
    assert_eq!(
        digests,
        (
            0xa32b_d19d_0d0d_cce0,
            0x907c_703b_d3e7_e711,
            0xf7e6_59d5_9f06_f022
        ),
        "{digests:#x?}"
    );
}
