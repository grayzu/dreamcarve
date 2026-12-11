// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A Surface Rough of a contour heightmap levels at its terraces
//! (contour heightmap addendum, capability 175, slice 43; acceptance
//! 217): the generated pond roughed with a 1/4 in end mill and Leave 0
//! is the finished cut, and *The whole stock* clears the rest to the
//! Rest.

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
use dc_geometry::Point;
use dc_import::contour::pond::{
    self, CENTRE_MM, Habit, ISLAND_CENTRE_MM, ISLAND_RADIUS_MM, PageUnits, Pond, RADII_MM,
};
use dc_import::contour::read_regions;
use dc_job::model::{ContourChoice, ContourFile, add, footprint_outline, place_contour};
use dc_job::sim::{CellSpec, Grid, Heightfield, Outcome, build};
use dc_job::simulate::plan;
use dc_job::{EstimateConfig, ProgramSplit};
use dc_project::test_support::{sample_project, sample_surface_rough};
use dc_project::{Boundary, ModelShape, Operation, Project, SurfaceRoughOp, ToolId};

const THICKNESS_MM: f64 = 18.0;

/// The 1/4 in end mill's radius, mm.
const BIT_RADIUS_MM: f64 = 3.175;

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

fn pond_file(habit: Habit) -> ContourFile {
    let text = pond::pond_svg(&Pond {
        habit,
        units: PageUnits::Mm,
    });
    let (read, _) = read_regions(text.as_bytes(), 0).unwrap();
    ContourFile {
        name: "pond.svg".into(),
        read,
        source: None,
    }
}

fn with_rough(mut project: Project, boundary: Boundary) -> Project {
    let target = project.instances.last().unwrap().id.clone();
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            targets: vec![target],
            tool: ToolId::new("t1"),
            leave_radial_mm: 0.0,
            leave_axial_mm: 0.0,
            boundary,
            ..sample_surface_rough()
        }));
    project
}

/// The nested pond read going down (Invert on), Top 0, Depth 7.5.
fn pond_lake() -> Project {
    let project = stock();
    let placed = place_contour(
        &project,
        &[pond_file(Habit::Nested)],
        &ContourChoice {
            name: "Pond".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 7.5,
            inverted: true,
            margin_mm: 0.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    with_rough(add(&project, &placed).unwrap(), Boundary::ToModelEdge)
}

/// The simulated stock after every program.
fn simulated(project: &Project) -> (Grid, Heightfield) {
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    assert!(!built.findings.has_errors(), "{:?}", built.findings);
    let generated = built.generated.unwrap();
    let planned = plan(project, &generated, &EstimateConfig::default()).unwrap();
    let board = &planned.boards[0];
    let grid = Grid::of(board.width_mm, board.height_mm, CellSpec::CellMm(0.25)).unwrap();
    let stock = Heightfield::uncut(grid, board.thickness_mm).unwrap();
    match build(stock, &board.sim_runs(), 0, &mut |_, _| {}, &mut |_| true).unwrap() {
        Outcome::Finished(field) => (grid, field),
        Outcome::Stopped => panic!("not told to stop"),
    }
}

/// How far `p` is from the nearest drawn line, mm (radially, a little
/// under the true distance, so the test keeps clear).
fn clearance_mm(p: Point) -> f64 {
    let (dx, dy) = (p.x - CENTRE_MM.x, p.y - CENTRE_MM.y);
    let (r, theta) = (dx.hypot(dy), dy.atan2(dx));
    let curves = (0..RADII_MM.len())
        .map(|k| (r - pond::curve_radius_mm(k, theta)).abs() * 0.8)
        .fold(f64::INFINITY, f64::min);
    let island =
        ((p.x - ISLAND_CENTRE_MM.x).hypot(p.y - ISLAND_CENTRE_MM.y) - ISLAND_RADIUS_MM).abs();
    curves.min(island)
}

/// Every Z a cutting (G1) move of `text` goes to, mm.
fn cutting_zs(text: &str) -> Vec<f64> {
    text.lines()
        .filter(|l| l.starts_with("G1") || l.starts_with("G01"))
        .flat_map(|l| l.split_whitespace())
        .filter_map(|w| w.strip_prefix('Z'))
        .filter_map(|n| n.parse::<f64>().ok())
        .collect()
}

#[test]
fn the_rough_levels_at_every_terrace() {
    let project = pond_lake();
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(!built.findings.has_errors(), "{:?}", built.findings);
    let zs: Vec<f64> = built
        .programs
        .iter()
        .flat_map(|p| cutting_zs(&p.text))
        .collect();
    for band in 1..=5 {
        let z = -1.5 * f64::from(band);
        assert!(
            zs.iter().any(|v| (v - z).abs() < 1e-3),
            "no level at {z}: {:?}",
            {
                let mut d: Vec<f64> = zs.clone();
                d.sort_by(f64::total_cmp);
                d.dedup();
                d
            }
        );
    }
    let lowest = zs.iter().copied().fold(f64::INFINITY, f64::min);
    assert!((lowest + 7.5).abs() < 1e-3, "{lowest}");
}

#[test]
fn the_terraces_are_cut_flat_at_their_heights() {
    let project = pond_lake();
    let (grid, field) = simulated(&project);
    let mut checked = 0;
    for j in (0..560).step_by(3) {
        for i in (0..800).step_by(3) {
            let p = grid.centre(i, j);
            if clearance_mm(p) <= BIT_RADIUS_MM + 0.3 {
                continue;
            }
            let band = pond::band_at(p);
            let want = THICKNESS_MM - 1.5 * band as f64;
            let got = field.z_mm(i, j).unwrap();
            assert!(
                (got - want).abs() <= 1e-3,
                "{p:?} band {band}: {got} for {want}"
            );
            checked += 1;
        }
    }
    assert!(checked > 10_000, "{checked}");
}

/// Acceptance 217's worked example going up: five nested layers (the
/// pond's page left out), Top 0, Depth 5, Band margin 3 mm, the Rest
/// cleared to the bottom, roughed with *The whole stock*.
#[test]
fn the_whole_stock_clears_the_rest_to_the_rest() {
    let project = stock();
    let mut placed = place_contour(
        &project,
        &[pond_file(Habit::Nested)],
        &ContourChoice {
            name: "Mountain".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 5.0,
            inverted: false,
            margin_mm: 3.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    let ModelShape::Contour(contour) = &mut placed.models[0].shape else {
        panic!("not a contour heightmap");
    };
    contour.rows[0].include = false;
    placed.definitions[0].profiles = footprint_outline(contour).unwrap();
    let project = with_rough(add(&project, &placed).unwrap(), Boundary::WholeStock);
    let (grid, field) = simulated(&project);
    let (mut beyond, mut band) = (0, 0);
    for j in (0..560).step_by(2) {
        for i in (0..800).step_by(2) {
            let p = grid.centre(i, j);
            let (dx, dy) = (p.x - CENTRE_MM.x, p.y - CENTRE_MM.y);
            let (r, theta) = (dx.hypot(dy), dy.atan2(dx));
            let edge = pond::curve_radius_mm(0, theta);
            let got = field.z_mm(i, j).unwrap();
            // Where the bit reaches: a round bit kept on the stock leaves
            // its corners.
            let reached = p.x.min(200.0 - p.x).min(p.y).min(140.0 - p.y) >= BIT_RADIUS_MM;
            if r > edge + 3.0 + BIT_RADIUS_MM + 0.5 && reached {
                assert!((got - 13.0).abs() <= 1e-3, "{p:?} beyond: {got}");
                beyond += 1;
            } else if r > edge + 0.5 * BIT_RADIUS_MM + 0.3 && r < edge + 3.0 - 0.3 {
                // Within the band, where the bit reaches its floor.
                if (r - edge) > BIT_RADIUS_MM.min(1.5) {
                    assert!((got - 14.0).abs() <= 1e-3, "{p:?} band: {got}");
                    band += 1;
                }
            }
        }
    }
    assert!(beyond > 1_000 && band > 10, "{beyond} {band}");
}

/// Acceptance 217, going down with the default Rest, *Left at the Top*:
/// the lake (the pond's page left out) roughed with *The whole stock*
/// cuts nothing beyond its footprint, and its land is the board.
#[test]
fn going_down_with_the_rest_at_the_top_nothing_round_the_lake_is_cut() {
    let project = stock();
    let mut placed = place_contour(
        &project,
        &[pond_file(Habit::Nested)],
        &ContourChoice {
            name: "Lake".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 5.0,
            inverted: true,
            margin_mm: 0.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    let ModelShape::Contour(contour) = &mut placed.models[0].shape else {
        panic!("not a contour heightmap");
    };
    contour.rows[0].include = false;
    placed.definitions[0].profiles = footprint_outline(contour).unwrap();
    let project = with_rough(add(&project, &placed).unwrap(), Boundary::WholeStock);
    let (grid, field) = simulated(&project);
    let mut beyond = 0;
    for j in (0..560).step_by(4) {
        for i in (0..800).step_by(4) {
            let p = grid.centre(i, j);
            let (dx, dy) = (p.x - CENTRE_MM.x, p.y - CENTRE_MM.y);
            let (r, theta) = (dx.hypot(dy), dy.atan2(dx));
            if r > pond::curve_radius_mm(0, theta) + 0.05 {
                assert!(
                    (field.z_mm(i, j).unwrap() - THICKNESS_MM).abs() <= 1e-9,
                    "{p:?}"
                );
                beyond += 1;
            }
        }
    }
    assert!(beyond > 1_000, "{beyond}");
}

/// Capability 175 and acceptance 217: a terrace narrower than the bit
/// is warned of (`surface_floor_collapsed`) and left, as a mesh's flat
/// is. A 40 × 30 mm drawing, a slot 3 mm wide across it painted first
/// and two blocks over it after, going up with the Rest at the Top: the
/// slot's floor is 120 mm² of flat, four times the bit's disc, and half
/// as wide as the bit.
#[test]
fn a_narrow_terrace_is_warned() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="30mm" viewBox="0 0 40 30">
<rect id="slot" x="0" y="0" width="40" height="30" fill="#2060c0"/>
<rect id="low" x="0" y="0" width="40" height="13.5" fill="#c04020"/>
<rect id="high" x="0" y="16.5" width="40" height="13.5" fill="#c04020"/>
</svg>"##;
    let (read, _) = read_regions(svg.as_bytes(), 0).unwrap();
    let mut project = stock();
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 80.0;
    let placed = place_contour(
        &project,
        &[ContourFile {
            name: "slot.svg".into(),
            read,
            source: None,
        }],
        &ContourChoice {
            name: "Slot".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 6.0,
            inverted: false,
            margin_mm: 0.0,
            rest: Some(dc_project::RestLevel::Top),
            width_mm: None,
        },
    )
    .unwrap();
    let project = with_rough(add(&project, &placed).unwrap(), Boundary::ToModelEdge);
    // The slot is all there is below the Top, so the rough cuts nothing
    // at all, and says why: the flat has no room for the bit.
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built
            .findings
            .warnings
            .iter()
            .any(|w| w.code.as_deref() == Some("surface_floor_collapsed")),
        "{:?}",
        built.findings.warnings
    );
    // Nothing is cut at the slot's floor, 6 mm down.
    let zs: Vec<f64> = built
        .programs
        .iter()
        .flat_map(|p| cutting_zs(&p.text))
        .collect();
    assert!(zs.iter().all(|z| *z > -6.0 + 1e-3), "{zs:?}");
}
