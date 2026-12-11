// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Contour heightmaps from the generated pond (contour heightmap
//! addendum, slice 40: acceptance 211's heights, S31 and 218's programs;
//! design addendum, "Test plan → Heights from the regions").

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::DATE;
use dc_geometry::{Point, Rect};
use dc_import::contour::pond::{
    self, CENTRE_MM, Habit, ISLAND_CENTRE_MM, ISLAND_RADIUS_MM, PageUnits, Pond, RADII_MM,
};
use dc_import::contour::read_regions;
use dc_job::ProgramSplit;
use dc_job::model::{ContourChoice, ContourFile, add, place_contour, world_surface};
use dc_project::test_support::{sample_project, sample_surface_rough};
use dc_project::{
    Boundary, GroupBy, InstanceId, ModelShape, Operation, PostProcessorRef, Problem, Project,
    SurfaceRoughOp, ToolId, load, save, validate,
};

/// The pond's heights: Top 0, Depth 7.5 mm on 18 mm stock, so band `b`
/// stands at `18 − 1.5 b`.
const THICKNESS_MM: f64 = 18.0;

fn band_z_mm(band: usize) -> f64 {
    THICKNESS_MM - 1.5 * band as f64
}

fn choice(inverted: bool) -> ContourChoice {
    ContourChoice {
        name: "Pond".into(),
        group_by: None,
        top_mm: 0.0,
        depth_mm: 7.5,
        inverted,
        margin_mm: 0.0,
        rest: None,
        width_mm: None,
    }
}

fn file(name: &str, text: &str, index: u32) -> ContourFile {
    let (read, warnings) = read_regions(text.as_bytes(), index).unwrap();
    assert_eq!(warnings, vec![], "{name}");
    ContourFile {
        name: name.into(),
        read,
        source: None,
    }
}

/// An 18 mm stock the pond's page, holding only the pond.
fn stock() -> Project {
    let mut project = sample_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = 200.0;
    project.stock.height_mm = 140.0;
    project.stock.thickness_mm = Some(THICKNESS_MM);
    project
}

/// The pond added from `files`, read the way its habit wants: stacked
/// sheets with Invert off, nested shapes with it on.
fn pond_project(files: &[ContourFile], habit: Habit) -> Project {
    let project = stock();
    let placed = place_contour(&project, files, &choice(habit == Habit::Nested)).unwrap();
    add(&project, &placed).unwrap()
}

fn one_file(habit: Habit, units: PageUnits) -> Project {
    let text = pond::pond_svg(&Pond { habit, units });
    pond_project(&[file("pond.svg", &text, 0)], habit)
}

fn per_file(habit: Habit) -> Project {
    let layers = pond::pond_layer_svgs(&Pond {
        habit,
        units: PageUnits::Mm,
    });
    let files: Vec<ContourFile> = layers
        .iter()
        .enumerate()
        .map(|(k, (name, text))| file(name, text, u32::try_from(k).unwrap()))
        .collect();
    pond_project(&files, habit)
}

fn instance(project: &Project) -> InstanceId {
    project.instances.last().unwrap().id.clone()
}

/// How far `p` is from the nearest drawn line, mm, by the closed form
/// (radially, which is within a few percent of the true distance for
/// these curves, so the test keeps well clear).
fn clearance_mm(p: Point) -> f64 {
    let (dx, dy) = (p.x - CENTRE_MM.x, p.y - CENTRE_MM.y);
    let (r, theta) = (dx.hypot(dy), dy.atan2(dx));
    let curves = (0..RADII_MM.len())
        .map(|k| (r - pond::curve_radius_mm(k, theta)).abs() * 0.8)
        .fold(f64::INFINITY, f64::min);
    let island =
        ((p.x - ISLAND_CENTRE_MM.x).hypot(p.y - ISLAND_CENTRE_MM.y) - ISLAND_RADIUS_MM).abs();
    let page = p.x.min(p.y).min(200.0 - p.x).min(140.0 - p.y).abs();
    curves.min(island).min(page)
}

fn units(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// The model's placed heights, asked at each point.
fn placed_terraces(project: &Project) -> dc_geometry::terrace::Terraces {
    let model = project.models.last().unwrap();
    let inst = project.instances.last().unwrap();
    let (top, bottom) = (inst.z_top_mm.unwrap(), inst.z_bottom_mm.unwrap());
    model
        .local_terraces()
        .unwrap()
        .unwrap()
        .placed(inst.transform, |f| bottom + f * (top - bottom))
        .unwrap()
}

fn check_heights(project: &Project, what: &str) {
    let terraces = placed_terraces(project);
    let mut next = units(7);
    let mut asked = 0;
    while asked < 10_000 {
        let p = Point::new(next() * 200.0, next() * 140.0);
        if clearance_mm(p) <= 0.01 {
            continue;
        }
        asked += 1;
        let want = band_z_mm(pond::band_at(p));
        let got = terraces.height_at(p);
        assert!(
            (got - want).abs() <= 1e-9,
            "{what} at {p:?}: {got} for {want}"
        );
    }
}

#[test]
fn the_pond_heights_match_the_oracle_in_both_habits_and_units() {
    for habit in [Habit::Stacked, Habit::Nested] {
        for units in [PageUnits::Mm, PageUnits::Inch] {
            check_heights(&one_file(habit, units), &format!("{habit:?} {units:?}"));
        }
    }
}

#[test]
fn one_file_a_region_makes_the_heights_of_the_one_file() {
    for habit in [Habit::Stacked, Habit::Nested] {
        let project = per_file(habit);
        let ModelShape::Contour(contour) = &project.models.last().unwrap().shape else {
            panic!("not a contour heightmap");
        };
        assert_eq!(contour.group_by, GroupBy::File);
        assert_eq!(contour.rows.len(), 6);
        check_heights(&project, &format!("{habit:?} per file"));
    }
}

#[test]
fn the_highest_over_a_cell_is_never_below_a_point_of_it() {
    let project = one_file(Habit::Stacked, PageUnits::Mm);
    let terraces = placed_terraces(&project);
    let mut next = units(11);
    for _ in 0..10_000 {
        let size = 0.04 + next() * 1.96;
        let min = Point::new(next() * 196.0, next() * 136.0);
        let cell = Rect {
            min,
            max: Point::new(min.x + size, min.y + size),
        };
        let got = terraces.highest_over(cell);
        let mut point = units(13);
        let mut highest = f64::NEG_INFINITY;
        for _ in 0..1_000 {
            let p = Point::new(min.x + point() * size, min.y + point() * size);
            highest = highest.max(band_z_mm(pond::band_at(p)));
        }
        // Never below the oracle at any point; above it only where a
        // drawn line within 0.01 mm of the cell (the fit) reaches in.
        assert!(got >= highest - 1e-9, "{cell:?}: {got} < {highest}");
        if got > highest + 1e-9 {
            let grown = 0.02;
            let mut reach = f64::NEG_INFINITY;
            for i in 0..=40 {
                for j in 0..=40 {
                    let p = Point::new(
                        min.x - grown + (size + 2.0 * grown) * f64::from(i) / 40.0,
                        min.y - grown + (size + 2.0 * grown) * f64::from(j) / 40.0,
                    );
                    reach = reach.max(band_z_mm(pond::band_at(p)));
                }
            }
            assert!(got <= reach + 1e-9, "{cell:?}: {got} > {reach}");
        }
    }
}

#[test]
fn the_simulations_kept_surface_is_the_terraces() {
    let project = one_file(Habit::Nested, PageUnits::Mm);
    let area = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(200.0, 140.0),
    };
    let grid = world_surface(&project, &instance(&project), area, 0.5).unwrap();
    let terraces = placed_terraces(&project);
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let cell = grid.cell_rect(i, j);
            let middle = Point::new(
                f64::midpoint(cell.min.x, cell.max.x),
                f64::midpoint(cell.min.y, cell.max.y),
            );
            assert_eq!(grid.z_mm(i, j), Some(terraces.height_at(middle)));
        }
    }
}

#[test]
fn the_pond_model_saves_and_loads_as_itself() {
    let project = one_file(Habit::Nested, PageUnits::Mm);
    let text = save(&project).unwrap();
    assert!(text.contains("\"kind\": \"contour\""));
    assert!(text.contains("\"version\": 34"));
    let loaded = load(text.as_bytes()).unwrap();
    assert_eq!(loaded.project, project);
    assert_eq!(save(&loaded.project).unwrap(), text);
    assert_eq!(
        loaded.project.models[0].key(),
        project.models[0].key(),
        "the key is the same"
    );
}

#[test]
fn the_pond_validates_clean() {
    let project = one_file(Habit::Stacked, PageUnits::Mm);
    let problems = validate(&project);
    assert!(
        problems
            .iter()
            .all(|p| p.severity() != dc_project::Severity::Error),
        "{problems:?}"
    );
}

/// S31: a Top above the stock, a Depth below its bottom, or a custom
/// height past it, is an error that names the level, never clamped.
#[test]
fn a_level_past_the_stock_is_an_error_that_stops_export() {
    for (top, bottom) in [(19.0, 11.5), (18.0, -1.0)] {
        let mut project = rough_project(one_file(Habit::Stacked, PageUnits::Mm));
        let inst = project.instances.last_mut().unwrap();
        inst.z_top_mm = Some(top);
        inst.z_bottom_mm = Some(bottom);
        let problems = validate(&project);
        assert!(
            problems
                .iter()
                .any(|p| matches!(p, Problem::ContourDepthOutOfStock { .. })),
            "{problems:?}"
        );
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(built.programs.is_empty());
        assert!(
            built
                .findings
                .errors
                .iter()
                .any(|e| e.message.contains("outside the stock")),
            "{:?}",
            built.findings.errors
        );
    }
    // A custom place past the bottom.
    let mut project = rough_project(one_file(Habit::Stacked, PageUnits::Mm));
    let ModelShape::Contour(contour) = &mut project.models.last_mut().unwrap().shape else {
        panic!("not a contour heightmap");
    };
    contour.custom = true;
    for row in &mut contour.rows {
        row.place = Some(0.5);
    }
    contour.rest_place = Some(3.0);
    assert!(validate(&project).iter().any(|p| matches!(
        p,
        Problem::ContourDepthOutOfStock { level, .. } if level == "the rest"
    )));
}

/// A Surface Rough of the pond with the 1/4 in end mill, Leave 0.
fn rough_project(mut project: Project) -> Project {
    let target = instance(&project);
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            targets: vec![target],
            tool: ToolId::new("t1"),
            leave_radial_mm: 0.0,
            leave_axial_mm: 0.0,
            boundary: Boundary::ToModelEdge,
            ..sample_surface_rough()
        }));
    project
}

/// Every Z a program moves to, mm.
fn z_words(text: &str) -> Vec<f64> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('(') && !l.trim_start().starts_with(';'))
        .flat_map(|l| l.split_whitespace())
        .filter_map(|w| w.strip_prefix('Z'))
        .filter_map(|n| n.parse::<f64>().ok())
        .collect()
}

/// Acceptance 218 for the slices so far, S23–S27: the pond's rough
/// exports on three post-processors, every program through the export
/// safety pass, none below the model's bottom.
#[test]
fn the_pond_rough_exports_through_the_safety_pass_on_three_posts() {
    for post in ["grblhal", "linuxcnc", "mach3"] {
        let mut project = rough_project(one_file(Habit::Nested, PageUnits::Mm));
        project.post_processor = PostProcessorRef::latest(post).unwrap();
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(
            built.findings.errors.is_empty(),
            "{post}: {:?}",
            built.findings.errors
        );
        assert!(!built.programs.is_empty(), "{post}");
        for program in &built.programs {
            let zs = z_words(&program.text);
            assert!(!zs.is_empty());
            // Work zero at the stock top: the model's bottom is 7.5 mm down.
            let lowest = zs.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(lowest >= -7.5 - 1e-6, "{post}: {lowest}");
        }
    }
}

/// The benchmark of "What it costs": the pond's grids timed always, the
/// large map only with `DREAMCARVE_BENCH=1`. It asserts answers, not
/// times; run with `--nocapture` to read them.
#[test]
fn bench_the_height_query() {
    use std::time::Instant;
    let project = one_file(Habit::Stacked, PageUnits::Mm);
    let terraces = placed_terraces(&project);
    let area = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(200.0, 140.0),
    };
    let started = Instant::now();
    let grid =
        dc_geometry::HeightGrid::from_fn(area, 0.1, |cell| Some(terraces.highest_over(cell)))
            .unwrap();
    println!(
        "pond: {} × {} cells of 0.1 mm in {:.3} s",
        grid.nx(),
        grid.ny(),
        started.elapsed().as_secs_f64()
    );
    assert_eq!(grid.nx(), 2000);
    if std::env::var_os("DREAMCARVE_BENCH").is_none() {
        return;
    }
    let map = pond::large_map();
    let started = Instant::now();
    let read = file("map.svg", &map.svg, 0);
    let read_s = started.elapsed().as_secs_f64();
    let mut a3 = stock();
    a3.stock.width_mm = 297.0;
    a3.stock.height_mm = 420.0;
    let started = Instant::now();
    let placed = place_contour(
        &a3,
        &[read],
        &ContourChoice {
            group_by: Some(GroupBy::Path),
            ..choice(false)
        },
    )
    .unwrap();
    let parts_s = started.elapsed().as_secs_f64();
    let project = add(&a3, &placed).unwrap();
    let terraces = placed_terraces(&project);
    let a3_area = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(297.0, 420.0),
    };
    let started = Instant::now();
    let coarse =
        dc_geometry::HeightGrid::from_fn(a3_area, 0.175, |cell| Some(terraces.highest_over(cell)))
            .unwrap();
    let coarse_s = started.elapsed().as_secs_f64();
    let started = Instant::now();
    let mut tiles = 0_usize;
    let mut y = 0.0;
    while y < 420.0 {
        let mut x = 0.0;
        while x < 297.0 {
            let tile = Rect {
                min: Point::new(x, y),
                max: Point::new(x + 64.0 * 0.04, y + 64.0 * 0.04),
            };
            let _ = dc_geometry::HeightGrid::from_fn(tile, 0.04, |cell| {
                Some(terraces.highest_over(cell))
            })
            .unwrap();
            tiles += 1;
            x += 64.0 * 0.04;
        }
        y += 64.0 * 0.04;
    }
    let fine_s = started.elapsed().as_secs_f64();
    println!(
        "large map: {} regions, {} edges; read {read_s:.2} s, visible parts {parts_s:.2} s, coarse grid of {} cells {coarse_s:.2} s, {tiles} fine tiles {fine_s:.2} s",
        map.regions,
        terraces.edge_count(),
        coarse.nx() * coarse.ny()
    );
}
