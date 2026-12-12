// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A Surface Rough of a contour heightmap drawn like a traced map: a
//! shore that wanders, drawn as curves with a turn at every point, and
//! regions round it that go down (Invert on). Such a map's level areas
//! have outlines of thousands of short sides, and `cavalier_contours`
//! can fail to offset one of them by the radial leave or the tool's
//! radius at every tolerance `dc_geometry::offset` tries: it returned
//! open pieces, which were closed into a wrong area, so the rough laid
//! its rings by one inset and held them to another, and failed S9
//! (`off_material`, a defect) on every such map, whatever the tool,
//! the clearance or the order (2026-12-11). And a pit under a twentieth
//! of such a map, below a step level, was never cut to its floor. The
//! drawings are generated here, from a seed.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test code reports failure by panicking"
)]

mod common;

use common::DATE;
use dc_import::contour::read_regions;
use dc_job::ProgramSplit;
use dc_job::model::{ContourChoice, ContourFile, add, place_contour};
use dc_project::test_support::{sample_project, sample_surface_rough};
use dc_project::{
    Boundary, ClearanceStrategy, Operation, Project, SurfaceOrder, SurfaceRoughOp, ToolId,
};
use std::f64::consts::TAU;
use std::fmt::Write as _;

const THICKNESS_MM: f64 = 18.0;

/// The map's Depth below its Top at the stock's top.
const DEPTH_MM: f64 = 12.0;

/// How far the stock reaches past the page on every side, mm.
const STOCK_MARGIN_MM: f64 = 10.0;

/// The next of a xorshift sequence, in `[0, 1)`.
fn next_unit(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 11) as f64 / (1_u64 << 53) as f64
}

/// A traced shore: `n` points round `centre`, a radius that wanders by
/// up to `wander_mm / 2` from one point to the next within 30 % of
/// `r0_mm`, and one point in twenty thrown out or in by up to three
/// times `wander_mm`: inlets and points a few tenths of a millimetre
/// wide. Counter-clockwise, Y-up.
fn shore(n: usize, centre: (f64, f64), r0_mm: f64, seed: u64, wander_mm: f64) -> Vec<(f64, f64)> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut r = r0_mm;
    (0..n)
        .map(|i| {
            let theta = TAU * i as f64 / n as f64;
            r = (r + (next_unit(&mut state) - 0.5) * wander_mm).clamp(0.7 * r0_mm, 1.3 * r0_mm);
            let spike = if next_unit(&mut state) < 0.05 {
                (next_unit(&mut state) - 0.5) * wander_mm * 6.0
            } else {
                0.0
            };
            let at = r + spike;
            (centre.0 + at * theta.cos(), centre.1 + at * theta.sin())
        })
        .collect()
}

/// `points` as a closed SVG path of cubic Béziers through every point
/// (Catmull-Rom), on a page `page_height_mm` high: SVG's Y goes down.
fn curve_path(points: &[(f64, f64)], page_height_mm: f64) -> String {
    let n = points.len();
    let at = |i: usize| points[i % n];
    let mut d = String::new();
    let _ = write!(d, "M{:.4} {:.4}", at(0).0, page_height_mm - at(0).1);
    for i in 0..n {
        let (p0, p1, p2, p3) = (at(i + n - 1), at(i), at(i + 1), at(i + 2));
        let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
        let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
        let _ = write!(
            d,
            " C{:.4} {:.4} {:.4} {:.4} {:.4} {:.4}",
            c1.0,
            page_height_mm - c1.1,
            c2.0,
            page_height_mm - c2.1,
            p2.0,
            page_height_mm - p2.1
        );
    }
    d.push_str(" Z");
    d
}

/// An SVG page `size_mm` with the page's rectangle painted first and
/// then each of `paths`, a path's `d` and its fill rule, in its own
/// colour.
fn page_svg(size_mm: (f64, f64), paths: &[(String, &str)]) -> String {
    let (w, h) = size_mm;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n<rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"#808080\"/>\n"
    );
    for (k, (d, rule)) in paths.iter().enumerate() {
        let colour = 0x10_30_70 + 0x10_10_20 * k;
        let _ = writeln!(
            svg,
            "<path fill=\"#{colour:06x}\" fill-rule=\"{rule}\" d=\"{d}\"/>"
        );
    }
    svg.push_str("</svg>\n");
    svg
}

/// How a map is roughed.
#[derive(Debug, Clone)]
struct Rough {
    inverted: bool,
    clearance: ClearanceStrategy,
    order: SurfaceOrder,
    leave_mm: f64,
    diameter_mm: f64,
}

impl Rough {
    /// The maintainer's settings of 2026-12-11: going down, offset rings
    /// by area, 0.32 mm left each way, a 1/4 in end mill stepping down
    /// its diameter and over 80 % of it.
    fn reported() -> Self {
        Self {
            inverted: true,
            clearance: ClearanceStrategy::Offset,
            order: SurfaceOrder::ByArea,
            leave_mm: 0.32,
            diameter_mm: 6.35,
        }
    }
}

/// The stock round the page of `size_mm`, with `svg` read as one model
/// per offset in `at_mm` (Top 0, Depth [`DEPTH_MM`], Rest at the Top),
/// and every model roughed *To the model's edge* as `rough` says.
fn roughed(svg: &str, size_mm: (f64, f64), at_mm: &[(f64, f64)], rough: &Rough) -> Project {
    let (read, _) = read_regions(svg.as_bytes(), 0).unwrap();
    let mut project = sample_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    let far_mm = at_mm
        .iter()
        .fold((0.0_f64, 0.0_f64), |m, a| (m.0.max(a.0), m.1.max(a.1)));
    project.stock.width_mm = far_mm.0 + size_mm.0 + 2.0 * STOCK_MARGIN_MM;
    project.stock.height_mm = far_mm.1 + size_mm.1 + 2.0 * STOCK_MARGIN_MM;
    project.stock.thickness_mm = Some(THICKNESS_MM);
    project.tools[0].diameter_mm = rough.diameter_mm;
    for (k, at) in at_mm.iter().enumerate() {
        let placed = place_contour(
            &project,
            &[ContourFile {
                name: format!("map{k}.svg"),
                read: read.clone(),
                source: None,
            }],
            &ContourChoice {
                name: format!("Map {k}"),
                group_by: None,
                top_mm: 0.0,
                depth_mm: DEPTH_MM,
                inverted: rough.inverted,
                margin_mm: 0.0,
                rest: None,
                width_mm: None,
            },
        )
        .unwrap();
        project = add(&project, &placed).unwrap();
        let instance = project.instances.last_mut().unwrap();
        instance.transform = instance.transform.then(dc_geometry::Transform::translate(
            STOCK_MARGIN_MM + at.0,
            STOCK_MARGIN_MM + at.1,
        ));
    }
    let targets = project.instances.iter().map(|i| i.id.clone()).collect();
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            targets,
            tool: ToolId::new("t1"),
            step_down_mm: Some(rough.diameter_mm),
            step_over_fraction: Some(0.8),
            clearance: rough.clearance.clone(),
            order: rough.order,
            leave_radial_mm: rough.leave_mm,
            leave_axial_mm: rough.leave_mm,
            boundary: Boundary::ToModelEdge,
            ..sample_surface_rough()
        }));
    project
}

/// The 120 × 90 mm page going down to one traced shore, seed 3: the
/// smallest generated map that failed as the maintainer's did.
fn one_shore() -> (String, (f64, f64)) {
    let size = (120.0, 90.0);
    let d = curve_path(&shore(300, (60.0, 45.0), 38.0, 93, 1.2), size.1);
    (page_svg(size, &[(d, "nonzero")]), size)
}

/// The reported fault on a generated map: a traced shore going down,
/// roughed with the maintainer's settings, generates and passes the
/// export safety pass. It failed with `off_material`: the radial
/// leave's inset of one level's area was `cavalier_contours`' open
/// pieces closed into a wrong area.
#[test]
fn a_traced_shore_going_down_is_roughed_inside_its_material() {
    let (svg, size) = one_shore();
    let project = roughed(&svg, size, &[(0.0, 0.0)], &Rough::reported());
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    assert!(!built.programs.is_empty());
}

// Map A and what a program cuts.

/// Map A, nested shores: on a 100 × 80 mm page, three traced shores
/// one inside another (seeded), the outer one holding two traced
/// islands as `evenodd` holes, so they stand at the page's level.
fn nested_map(seed: u64) -> (String, (f64, f64)) {
    let size = (100.0, 80.0);
    let centre = (50.0, 40.0);
    let mut outer = curve_path(&shore(240, centre, 32.0, seed, 1.0), size.1);
    for (k, at) in [(24.0, 40.0), (76.0, 40.0)].iter().enumerate() {
        outer.push(' ');
        outer.push_str(&curve_path(
            &shore(40, *at, 3.0, seed * 7 + k as u64, 0.2),
            size.1,
        ));
    }
    let middle = curve_path(&shore(180, centre, 20.0, seed + 100, 0.8), size.1);
    let inner = curve_path(&shore(120, centre, 9.0, seed + 200, 0.5), size.1);
    (
        page_svg(
            size,
            &[(outer, "evenodd"), (middle, "nonzero"), (inner, "nonzero")],
        ),
        size,
    )
}

/// How near a written move is to where it was meant: the programs are
/// written to three decimals in millimetres.
const WRITTEN_MM: f64 = 1e-3;

/// Every cutting move's end in `text` (G1, G2, G3; modal), work
/// coordinates: X, Y and Z in mm.
fn cutting_ends(text: &str) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    let mut at = [0.0_f64; 3];
    let mut motion = 0_u8;
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("");
        if line.trim_start().starts_with('(') {
            continue;
        }
        let mut moved = false;
        for word in line.split_whitespace() {
            let (letter, number) = word.split_at(1);
            let Ok(value) = number.parse::<f64>() else {
                continue;
            };
            match letter {
                "G" if [0.0, 1.0, 2.0, 3.0].contains(&value) => motion = value as u8,
                "X" => (at[0], moved) = (value, true),
                "Y" => (at[1], moved) = (value, true),
                "Z" => (at[2], moved) = (value, true),
                _ => {}
            }
        }
        if moved && motion != 0 {
            out.push(at);
        }
    }
    out
}

/// A pit under a twentieth of its map, roughed with a step under its
/// depth, is cut to its floor. Map A going down with the 1/8 in end
/// mill: the inner shore's pit (221 mm² of the 8,000 mm² page) has a
/// step level 2.475 mm above its floor, where everything else of the
/// map stands, and upstream's solid floor took that level's section,
/// over 95 % of the outline, as the whole outline below it: the pit
/// kept 2.475 mm, and the maintainer's map its two deepest terraces
/// (2026-12-11). A heightmap's section at a level holds every section
/// above it, so nothing is under anything and the rule only seals.
#[test]
fn a_pit_under_a_twentieth_of_the_map_is_roughed_to_its_floor() {
    let (svg, size) = nested_map(5);
    let rough = Rough {
        diameter_mm: 3.175,
        leave_mm: 0.0,
        ..Rough::reported()
    };
    let project = roughed(&svg, size, &[(0.0, 0.0)], &rough);
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    let lowest = built
        .programs
        .iter()
        .flat_map(|p| cutting_ends(&p.text))
        .map(|[_, _, z]| z)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (lowest + DEPTH_MM).abs() <= WRITTEN_MM,
        "the pit is cut to {lowest}, not {}",
        -DEPTH_MM
    );
}
