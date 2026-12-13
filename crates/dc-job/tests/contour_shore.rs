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

// The sweep: seeded layered maps, every way of roughing them.

/// A rectangle from `(x0, y0)` to `(x1, y1)` traced by hand: points
/// about 0.8 mm apart round it, counter-clockwise, each moved out or in
/// by a walk that strays up to `wander_mm` from the true side.
fn traced_rect(
    (x0, y0): (f64, f64),
    (x1, y1): (f64, f64),
    seed: u64,
    wander_mm: f64,
) -> Vec<(f64, f64)> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut off = 0.0_f64;
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let mut points = Vec::new();
    for k in 0..4 {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let length = (b.0 - a.0).hypot(b.1 - a.1);
        // The outward normal of a counter-clockwise side.
        let normal = ((b.1 - a.1) / length, -(b.0 - a.0) / length);
        let n = (length / 0.8).ceil() as usize;
        for i in 0..n {
            let t = i as f64 / n as f64;
            off = (off + (next_unit(&mut state) - 0.5) * 0.3 * wander_mm)
                .clamp(-wander_mm, wander_mm);
            points.push((
                a.0 + t * (b.0 - a.0) + off * normal.0,
                a.1 + t * (b.1 - a.1) + off * normal.1,
            ));
        }
    }
    points
}

/// The channels' widths, in cutter diameters.
const CHANNELS: [f64; 4] = [0.5, 1.0, 1.5, 2.5];

/// Map B, side by side: on a page 70 mm high, five traced strips
/// across it, two regions in turn, the channels between them
/// [`CHANNELS`] times `diameter_mm` wide at the page's level; the
/// middle strip holds a traced island.
fn channel_map(seed: u64, diameter_mm: f64) -> (String, (f64, f64)) {
    channel_map_with(seed, diameter_mm, CHANNELS)
}

/// [`channel_map`] with channels `widths` times `diameter_mm` wide.
fn channel_map_with(seed: u64, diameter_mm: f64, widths: [f64; 4]) -> (String, (f64, f64)) {
    let strip_mm = 12.0;
    let height = 70.0;
    let mut x = 6.0;
    let mut strips = Vec::new();
    for (k, gap) in std::iter::once(0.0).chain(widths).enumerate() {
        x += gap * diameter_mm;
        strips.push(traced_rect(
            (x, 8.0),
            (x + strip_mm, height - 8.0),
            seed * 11 + k as u64,
            0.4,
        ));
        x += strip_mm;
    }
    let size = (x + 6.0, height);
    let path_of = |ks: &[usize]| {
        ks.iter()
            .map(|&k| curve_path(&strips[k], size.1))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut middle = path_of(&[2]);
    let island_at = (
        strips[2].iter().map(|p| p.0).sum::<f64>() / strips[2].len() as f64,
        height / 2.0,
    );
    middle.push(' ');
    middle.push_str(&curve_path(
        &shore(30, island_at, 2.0, seed + 300, 0.1),
        size.1,
    ));
    (
        page_svg(
            size,
            &[
                (path_of(&[0, 4]), "nonzero"),
                (middle, "evenodd"),
                (path_of(&[1, 3]), "nonzero"),
            ],
        ),
        size,
    )
}

/// One instance's terraces, placed, and its page in the stock, mm.
struct Placed {
    terraces: dc_geometry::terrace::Terraces,
    page: (dc_geometry::Point, dc_geometry::Point),
}

fn placed(project: &Project, size_mm: (f64, f64)) -> Vec<Placed> {
    project
        .instances
        .iter()
        .zip(&project.models)
        .map(|(inst, model)| {
            let (top, bottom) = (inst.z_top_mm.unwrap(), inst.z_bottom_mm.unwrap());
            let terraces = model
                .local_terraces()
                .unwrap()
                .unwrap()
                .placed(inst.transform, |f| bottom + f * (top - bottom))
                .unwrap();
            let a = inst.transform.apply(dc_geometry::Point::new(0.0, 0.0));
            let b = inst
                .transform
                .apply(dc_geometry::Point::new(size_mm.0, size_mm.1));
            Placed {
                terraces,
                page: (
                    dc_geometry::Point::new(a.x.min(b.x), a.y.min(b.y)),
                    dc_geometry::Point::new(a.x.max(b.x), a.y.max(b.y)),
                ),
            }
        })
        .collect()
}

/// Whether `p` is on a model's page, at least `inside_mm` in from its
/// edge.
fn on_page(models: &[Placed], p: dc_geometry::Point, inside_mm: f64) -> Option<&Placed> {
    models.iter().find(|m| {
        p.x >= m.page.0.x + inside_mm
            && p.x <= m.page.1.x - inside_mm
            && p.y >= m.page.0.y + inside_mm
            && p.y <= m.page.1.y - inside_mm
    })
}

/// The models' surface at `p`, mm above the stock's bottom: the
/// terraces of the page it is on, else the lowest of what each model
/// continues at beyond its edge (*To the model's edge* cuts that far
/// down beside a map going up).
fn surface_mm(models: &[Placed], p: dc_geometry::Point) -> f64 {
    match on_page(models, p, 0.0) {
        Some(m) => m.terraces.height_at(p),
        None => models
            .iter()
            .map(|m| m.terraces.height_at(p))
            .fold(f64::INFINITY, f64::min),
    }
}

/// What failed of one rough, or `None`.
fn sweep_one(svg: &str, size: (f64, f64), at_mm: &[(f64, f64)], rough: &Rough) -> Option<String> {
    let mut project = roughed(svg, size, at_mm, rough);
    project.post_processor = dc_project::PostProcessorRef::latest("grbl").unwrap();
    // S23–S27: the export safety pass is part of the build.
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    if !built.findings.errors.is_empty() {
        let first = &built.findings.errors[0].message;
        return Some(format!("{} error(s): {first}", built.findings.errors.len()));
    }
    let models = placed(&project, size);
    let radius_mm = rough.diameter_mm / 2.0;
    // No cutter tip below the surface and the axial leave.
    let mut cutting = 0;
    for [x, y, z] in built.programs.iter().flat_map(|p| cutting_ends(&p.text)) {
        if z >= -WRITTEN_MM {
            continue;
        }
        cutting += 1;
        let p = dc_geometry::Point::new(x, y);
        let floor = surface_mm(&models, p) - THICKNESS_MM + rough.leave_mm;
        if z < floor - WRITTEN_MM {
            return Some(format!("a cut at {x}, {y}, {z} is below {floor}"));
        }
    }
    if cutting < 100 {
        return Some(format!("{cutting} cutting moves"));
    }
    // The terraces are flat where the bit reaches: a point whose
    // surface is one height over a disc a little wider than the cutter
    // and its radial leave is cut to that height and the axial leave.
    let generated = built.generated.unwrap();
    let planned =
        dc_job::simulate::plan(&project, &generated, &dc_job::EstimateConfig::default()).unwrap();
    let board = &planned.boards[0];
    let grid = dc_job::sim::Grid::of(
        board.width_mm,
        board.height_mm,
        dc_job::sim::CellSpec::CellMm(0.25),
    )
    .unwrap();
    let stock = dc_job::sim::Heightfield::uncut(grid, board.thickness_mm).unwrap();
    let field = match dc_job::sim::build(stock, &board.sim_runs(), 0, &mut |_, _| {}, &mut |_| true)
        .unwrap()
    {
        dc_job::sim::Outcome::Finished(field) => field,
        dc_job::sim::Outcome::Stopped => panic!("not told to stop"),
    };
    let reach_mm = radius_mm + rough.leave_mm + 0.3;
    let mut flat = 0;
    let mut y = 1.0;
    while y < project.stock.height_mm {
        let mut x = 1.0;
        while x < project.stock.width_mm {
            let p = dc_geometry::Point::new(x, y);
            x += 1.0;
            let h = surface_mm(&models, p);
            let same = (1..=8).all(|ring| {
                let r = reach_mm * f64::from(ring) / 8.0;
                let n = (TAU * r / 0.4).ceil() as usize;
                (0..n).all(|k| {
                    let a = TAU * k as f64 / n as f64;
                    let q = dc_geometry::Point::new(p.x + r * a.cos(), p.y + r * a.sin());
                    (surface_mm(&models, q) - h).abs() < 1e-9
                })
            });
            // On a page: beside it a rough to the model's edge cuts a
            // ring, not the whole stock.
            let on_stock = on_page(&models, p, reach_mm).is_some();
            if !(same && on_stock) {
                continue;
            }
            let want = (h + rough.leave_mm).min(THICKNESS_MM);
            let (i, j) = grid.cell_at(p).unwrap();
            let got = field.z_mm(i, j).unwrap();
            if (got - want).abs() > WRITTEN_MM {
                return Some(format!("at {x}, {y} the terrace is at {got}, not {want}"));
            }
            flat += 1;
        }
        y += 1.0;
    }
    (flat < 100).then(|| format!("only {flat} points checked flat"))
}

/// Every way of roughing `map` (made for a cutter of the diameter it
/// is given) with that cutter, each model at one of `at_mm`; the
/// failures, named.
fn sweep(
    name: &str,
    map: impl Fn(f64) -> (String, (f64, f64)),
    at_mm: &[(f64, f64)],
    diameter_mm: f64,
) -> Vec<String> {
    let (svg, size) = map(diameter_mm);
    let mut failed = Vec::new();
    for inverted in [true, false] {
        for clearance in [
            ClearanceStrategy::Offset,
            ClearanceStrategy::Raster { angle_deg: 0.0 },
        ] {
            for order in [SurfaceOrder::ByArea, SurfaceOrder::ByLevel] {
                for leave_mm in [0.0, 0.32] {
                    let rough = Rough {
                        inverted,
                        clearance: clearance.clone(),
                        order,
                        leave_mm,
                        diameter_mm,
                    };
                    if let Some(why) = sweep_one(&svg, size, at_mm, &rough) {
                        failed.push(format!("{name}, {rough:?}: {why}"));
                    }
                }
            }
        }
    }
    failed
}

/// Map A, seed 5: nested shores and islands, both ways up, offset and
/// raster, by area and by level (one model: the two orders are one
/// surface, and are swept so a change to either is), leaves 0 and
/// 0.32, the 1/4 in and the 1/8 in end mills. Every rough generates,
/// passes the export safety pass on GRBL, never cuts below the surface
/// and its leave, and leaves the terraces flat where the bit reaches.
/// Before 2026-12-11, 10 of the sweep's 64 roughs failed: the 1/8 in
/// going up on Map B, offset with no leave, either order, with
/// `off_material`; and the 1/8 in going down on Map A, any clearance,
/// order or leave, left its pit 2.475 mm above its floor.
#[test]
fn every_rough_of_nested_shores_is_safe_and_flat() {
    let mut failed = Vec::new();
    for diameter_mm in [6.35, 3.175] {
        failed.extend(sweep(
            "nested shores",
            |_| nested_map(5),
            &[(0.0, 0.0)],
            diameter_mm,
        ));
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Map B with the 1/4 in end mill: channels half, one, one and a half
/// and two and a half cutters wide, an island; as above.
#[test]
fn every_rough_of_channels_a_quarter_inch_wide_is_safe_and_flat() {
    let failed = sweep(
        "channels, 1/4 in",
        |d| channel_map(7, d),
        &[(0.0, 0.0)],
        6.35,
    );
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Map B with the 1/8 in end mill; as above.
#[test]
fn every_rough_of_channels_an_eighth_inch_wide_is_safe_and_flat() {
    let failed = sweep(
        "channels, 1/8 in",
        |d| channel_map(7, d),
        &[(0.0, 0.0)],
        3.175,
    );
    assert!(failed.is_empty(), "{failed:#?}");
}

// A Waterline round a dense shore.

/// The radius of the 1/8 in cutters the Waterlines below use, mm.
const FINISH_RADIUS_MM: f64 = 3.175 / 2.0;

/// How far a Waterline's ring stands off the wall beyond the cutter's
/// radius on its finest cells, mm: a 0.04 mm cell's diagonal, the
/// thinning, the flattening and the margin (`waterline::stand_off_mm`).
const STAND_OFF_MM: f64 = 0.056_568_542_494_923_8 + 0.005 + 0.003 + 0.003;

/// How far past the cutter's radius and the stand-off a level's ring
/// may be from its wall, mm: the thinning of a dense level, 0.005 mm,
/// and the ring's flattening and chords, with room.
const RING_SLACK_MM: f64 = 0.03;

/// Within what fraction of the exact outline's length a level's ring
/// beside the wall must be.
const RING_LENGTH_FRACTION: f64 = 0.01;

/// The longest one build of the dense shore may take, in a test build.
const BUILD_BOUND_S: f64 = 30.0;

/// The 120 × 90 mm page going down to one traced shore of 2,000 points,
/// seed 93: each level's outline has over 16,000 sides, most of them
/// chords of the fitted curves a few hundredths of a millimetre long,
/// more than a Waterline took before 2026-12-11 (12,000), as the
/// maintainer's layered map had at Z 9 (18,248).
fn dense_shore() -> (String, (f64, f64)) {
    let size = (120.0, 90.0);
    let d = curve_path(&shore(2000, (60.0, 45.0), 38.0, 93, 1.2), size.1);
    (page_svg(size, &[(d, "nonzero")]), size)
}

/// The map of `svg` going down, finished with a Waterline stepping down
/// 1.5 mm with a 1/8 in end mill or ball nose, *To the model's edge*,
/// on post-processor `post`: the maintainer's walls finish.
fn waterlined(svg: &str, size: (f64, f64), ball: bool, post: &str) -> Project {
    let mut project = roughed(svg, size, &[(0.0, 0.0)], &Rough::reported());
    project.operations.clear();
    project.post_processor = dc_project::PostProcessorRef::latest(post).unwrap();
    project.tools[0].diameter_mm = 2.0 * FINISH_RADIUS_MM;
    project
        .tools
        .push(dc_project::test_support::tool_ball_3_175());
    let targets = project.instances.iter().map(|i| i.id.clone()).collect();
    project
        .operations
        .push(Operation::SurfaceFinish(dc_project::SurfaceFinishOp {
            targets,
            tool: ToolId::new(if ball { "t2" } else { "t1" }),
            strategy: dc_project::FinishStrategy::Waterline,
            step_down_mm: Some(1.5),
            adaptive: true,
            boundary: Boundary::ToModelEdge,
            ..dc_project::test_support::sample_surface_finish()
        }));
    project
}

/// The sides of every outline of `regions`.
fn sides_of(regions: &[dc_geometry::Region]) -> Vec<(dc_geometry::Point, dc_geometry::Point)> {
    regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .flat_map(|c| {
            let points: Vec<_> = c
                .polyline()
                .with_arcs_flattened(1e-4)
                .vertices()
                .iter()
                .map(|v| v.point())
                .collect();
            let n = points.len();
            (0..n)
                .map(|k| (points[k], points[(k + 1) % n]))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The distance from `p` to the segment from `a` to `b`, mm.
fn to_side_mm(p: dc_geometry::Point, (a, b): (dc_geometry::Point, dc_geometry::Point)) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq < 1e-18 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// A wall's sides filed in 1 mm squares, for the distance to it.
struct Wall {
    sides: Vec<(dc_geometry::Point, dc_geometry::Point)>,
    cells: std::collections::HashMap<(i64, i64), Vec<usize>>,
}

impl Wall {
    fn of(sides: Vec<(dc_geometry::Point, dc_geometry::Point)>) -> Self {
        let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> =
            std::collections::HashMap::new();
        for (k, (a, b)) in sides.iter().enumerate() {
            let (i0, i1) = (a.x.min(b.x).floor() as i64, a.x.max(b.x).floor() as i64);
            let (j0, j1) = (a.y.min(b.y).floor() as i64, a.y.max(b.y).floor() as i64);
            for i in i0..=i1 {
                for j in j0..=j1 {
                    cells.entry((i, j)).or_default().push(k);
                }
            }
        }
        Self { sides, cells }
    }

    /// The distance from `p` to the wall, mm, or `None` when it is
    /// farther than `within_mm`.
    fn distance_mm(&self, p: dc_geometry::Point, within_mm: f64) -> Option<f64> {
        let reach = within_mm.ceil() as i64;
        let (pi, pj) = (p.x.floor() as i64, p.y.floor() as i64);
        let mut best = f64::INFINITY;
        for i in pi - reach..=pi + reach {
            for j in pj - reach..=pj + reach {
                for &k in self.cells.get(&(i, j)).into_iter().flatten() {
                    best = best.min(to_side_mm(p, self.sides[k]));
                }
            }
        }
        (best <= within_mm).then_some(best)
    }
}

/// The surface's highest point over the disc of `radius_mm` round `p`,
/// for a cutter whose tip is at `p` and height `z`, measured against
/// its shape: how far the surface comes above the cutter there, mm
/// (positive is a gouge).
fn gouge_mm(models: &[Placed], p: dc_geometry::Point, z: f64, radius_mm: f64, ball: bool) -> f64 {
    let mut worst = surface_mm(models, p) - z;
    for ring in [0.5, 0.85, 1.0] {
        let r = radius_mm * ring;
        let n = (TAU * r / 0.1).ceil() as usize;
        // A ball's tip is under its centre; its edge is higher there.
        let lift = if ball {
            radius_mm - (radius_mm * radius_mm - r * r).max(0.0).sqrt()
        } else {
            0.0
        };
        for k in 0..n {
            let a = TAU * k as f64 / n as f64;
            let q = dc_geometry::Point::new(p.x + r * a.cos(), p.y + r * a.sin());
            worst = worst.max(surface_mm(models, q) - (z + lift));
        }
    }
    worst
}

/// The length of the ring at height `ring_z_mm` beside `wall`, a
/// level's section's outline: the cutting moves whose ends are both at
/// that height and within the cutter's radius and the
/// stand-off of the wall, give or take [`RING_SLACK_MM`]. Panics on a
/// cutting move at that height nearer the wall than the radius.
fn ring_beside_wall_mm(moves: &[dc_cam::Move], wall: &Wall, ring_z_mm: f64) -> f64 {
    let at_height = |z: f64| (z - ring_z_mm).abs() <= 2e-3;
    let near = FINISH_RADIUS_MM + STAND_OFF_MM + RING_SLACK_MM;
    let beside = |m: &dc_cam::Move| -> bool {
        if !at_height(m.to.z) {
            return false;
        }
        let p = dc_geometry::Point::new(m.to.x, m.to.y);
        match wall.distance_mm(p, near) {
            Some(d) => {
                assert!(
                    d >= FINISH_RADIUS_MM - 1e-6,
                    "a ring at Z {} is {d} mm from the wall at {p:?}",
                    m.to.z
                );
                d >= FINISH_RADIUS_MM + STAND_OFF_MM - RING_SLACK_MM
            }
            None => false,
        }
    };
    moves
        .windows(2)
        .filter(|w| matches!(w[1].kind, dc_cam::MoveKind::Linear) && beside(&w[0]) && beside(&w[1]))
        .map(|w| (w[1].to.x - w[0].to.x).hypot(w[1].to.y - w[0].to.y))
        .sum()
}

/// The length of the exact ring round `section`, a level's section:
/// the outlines of the map's pit there, its holes, offset inwards by the
/// cutter's radius and the stand-off, with nothing thinned.
fn exact_ring_mm(section: &[dc_geometry::Region]) -> f64 {
    let by_mm = FINISH_RADIUS_MM + STAND_OFF_MM;
    section
        .iter()
        .flat_map(|r| r.holes())
        .map(|hole| {
            // The hole as an area of its own, shrunk: whichever way the
            // offset's sign runs, the smaller result is the inset.
            let pit = hole.reversed();
            let a = dc_geometry::offset(&pit, -by_mm);
            let b = dc_geometry::offset(&pit, by_mm);
            let area = |cs: &[dc_geometry::Contour]| -> f64 {
                cs.iter().map(|c| c.signed_area_mm2().abs()).sum()
            };
            let inset = if area(&a) < area(&b) { a } else { b };
            inset.iter().map(|c| c.polyline().length_mm()).sum::<f64>()
        })
        .sum()
}

/// The reported fault (2026-12-11): a Waterline round a layered map's
/// dense shore was refused, its level's outline over 12,000 corners.
/// On a generated dense shore going down, with a 1/8 in end mill and
/// ball nose, on three post-processors, a Waterline generates and passes
/// the export safety pass; no cutting move has the surface above its
/// cutter; and every level has a ring beside the wall, its radius and
/// stand-off from it within [`RING_SLACK_MM`], as long as the exact
/// offset of the unthinned section within [`RING_LENGTH_FRACTION`].
/// Each build takes under [`BUILD_BOUND_S`].
#[test]
fn a_waterline_rings_every_level_of_a_dense_shore() {
    let (svg, size) = dense_shore();
    for ball in [false, true] {
        for post in ["grbl", "linuxcnc", "mach3"] {
            let project = waterlined(&svg, size, ball, post);
            let started = std::time::Instant::now();
            let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
            let took_s = started.elapsed().as_secs_f64();
            assert!(
                built.findings.errors.is_empty(),
                "ball {ball}, {post}: {:?}",
                built.findings.errors
            );
            assert!(!built.programs.is_empty());
            assert!(took_s < BUILD_BOUND_S, "ball {ball}, {post}: {took_s} s");
            if post != "grbl" {
                continue;
            }
            let models = placed(&project, size);
            let generated = built.generated.unwrap();
            let moves = &generated[0].toolpath.moves;
            // No cutter below the surface, the leave being 0.
            let mut cutting = 0;
            for m in moves
                .iter()
                .filter(|m| !matches!(m.kind, dc_cam::MoveKind::Rapid))
            {
                if m.to.z > THICKNESS_MM - 1e-6 {
                    continue;
                }
                cutting += 1;
                let p = dc_geometry::Point::new(m.to.x, m.to.y);
                let over = gouge_mm(&models, p, m.to.z, FINISH_RADIUS_MM, ball);
                assert!(
                    over <= 1e-6,
                    "ball {ball}: the surface is {over} mm into the cutter at {:?}",
                    m.to
                );
            }
            assert!(cutting > 1000, "{cutting} cutting moves");
            // Every level's ring beside the wall.
            let terraces = &models[0].terraces;
            let area = dc_geometry::Rect {
                min: dc_geometry::Point::new(0.0, 0.0),
                max: dc_geometry::Point::new(project.stock.width_mm, project.stock.height_mm),
            };
            let floor_mm = THICKNESS_MM - DEPTH_MM;
            let mut level_mm = THICKNESS_MM - 1.5;
            while level_mm > floor_mm - 1e-9 {
                // A ball falls by up to its radius, to the floor.
                let ring_z_mm = if ball {
                    (level_mm - FINISH_RADIUS_MM).max(floor_mm)
                } else {
                    level_mm
                };
                let section = terraces.section_above(level_mm + 1e-6, area);
                let exact_mm = exact_ring_mm(&section);
                let wall = Wall::of(sides_of(&section));
                let ring_mm = ring_beside_wall_mm(moves, &wall, ring_z_mm);
                assert!(exact_mm > 100.0, "{exact_mm}");
                assert!(
                    (ring_mm - exact_mm).abs() <= RING_LENGTH_FRACTION * exact_mm,
                    "ball {ball}, level {level_mm}: the ring beside the wall is {ring_mm} mm, the exact ring {exact_mm} mm"
                );
                level_mm -= 1.5;
            }
        }
    }
}

// Rest roughing (`docs/specs/phase-7/rest-rough.md`, acceptance 249,
// 253 and 254) on the generated maps.

/// The map of `svg` roughed with the maintainer's settings and then
/// rest roughed with a 1/8 in end mill (`t9`, `o3`), by area, on GRBL;
/// its build, its stock after the rough alone and after both (cells
/// 0.25 mm), and its models.
fn rest_roughed(
    svg: &str,
    size: (f64, f64),
) -> (
    dc_job::sim::Heightfield,
    dc_job::sim::Heightfield,
    Vec<Placed>,
) {
    let mut project = roughed(svg, size, &[(0.0, 0.0)], &Rough::reported());
    project.post_processor = dc_project::PostProcessorRef::latest("grbl").unwrap();
    let small = dc_project::Tool {
        id: ToolId::new("t9"),
        name: "1/8 in end mill".into(),
        diameter_mm: 3.175,
        ..project.tools[0].clone()
    };
    project.tools.push(small);
    let Operation::SurfaceRough(rough) = project.operations[0].clone() else {
        panic!("the rough is first");
    };
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            id: dc_project::OperationId::new("o3"),
            name: "Rough rest".into(),
            tool: ToolId::new("t9"),
            step_down_mm: Some(3.175),
            rest_of: Some(rough.id.clone()),
            ..rough
        }));
    // S23–S27 and S37: the export safety pass is part of the build.
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    let generated = built.generated.unwrap();
    let planned =
        dc_job::simulate::plan(&project, &generated, &dc_job::EstimateConfig::default()).unwrap();
    let board = &planned.boards[0];
    let grid = dc_job::sim::Grid::of(
        board.width_mm,
        board.height_mm,
        dc_job::sim::CellSpec::CellMm(0.25),
    )
    .unwrap();
    let runs = board.sim_runs();
    let cut = |count: usize| {
        let stock = dc_job::sim::Heightfield::uncut(grid, board.thickness_mm).unwrap();
        match dc_job::sim::build(stock, &runs[..count], 0, &mut |_, _| {}, &mut |_| true).unwrap() {
            dc_job::sim::Outcome::Finished(field) => field,
            dc_job::sim::Outcome::Stopped => panic!("not told to stop"),
        }
    };
    (cut(1), cut(2), placed(&project, size))
}

/// Acceptance 249 and 254 on a map: the rest lowers no cell farther
/// than its diameter (and a cell) from one the rough left standing over
/// the surface and the leave, and no cell is cut below the surface and
/// the axial leave.
fn rest_cuts_only_near_what_was_left(name: &str, svg: &str, size: (f64, f64)) {
    let leave_mm = Rough::reported().leave_mm;
    let (rough, both, models) = rest_roughed(svg, size);
    let grid = *rough.grid();
    let (nx, ny) = (grid.nx(), grid.ny());
    let mut left = Vec::new();
    let mut lowered = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let p = grid.centre(i, j);
            let (before, after) = (rough.z_mm(i, j).unwrap(), both.z_mm(i, j).unwrap());
            let surface = surface_mm(&models, p);
            assert!(
                after >= surface + leave_mm - 0.01 || surface >= THICKNESS_MM,
                "{name}: cut to {after} at {p:?}, under {surface} and the leave"
            );
            if before > surface + leave_mm + 0.05 {
                left.push(p);
            }
            if after < before - 0.01 {
                lowered.push(p);
            }
        }
    }
    assert!(!lowered.is_empty(), "{name}: the rest cuts nothing");
    let reach_mm = 3.175 + 2.0 * 0.25 + leave_mm;
    let bucket = |p: dc_geometry::Point| {
        (
            (p.x / reach_mm).floor() as i64,
            (p.y / reach_mm).floor() as i64,
        )
    };
    let mut buckets: std::collections::HashMap<(i64, i64), Vec<dc_geometry::Point>> =
        std::collections::HashMap::new();
    for q in &left {
        buckets.entry(bucket(*q)).or_default().push(*q);
    }
    for p in lowered {
        let (i, j) = bucket(p);
        let near = (i - 1..=i + 1).any(|a| {
            (j - 1..=j + 1).any(|b| {
                buckets
                    .get(&(a, b))
                    .is_some_and(|qs| qs.iter().any(|q| q.distance_to(p) <= reach_mm))
            })
        });
        assert!(
            near,
            "{name}: the rest lowered {p:?}, far from what the rough left"
        );
    }
}

/// The rest of a rough of the dense shore and of the channels (Map B,
/// channels 0.5 to 2.5 times the 1/4 in end mill): each exports through
/// the safety pass on GRBL and cuts only near what the rough left.
#[test]
fn a_rest_rough_of_the_dense_shore_and_the_channels_cuts_only_near_what_was_left() {
    let (svg, size) = dense_shore();
    rest_cuts_only_near_what_was_left("dense shore", &svg, size);
    let (svg, size) = channel_map(7, 6.35);
    rest_cuts_only_near_what_was_left("channels", &svg, size);
}

// What a rough leaves unreached and what a smaller bit would reach of it
// (`docs/specs/phase-7/rest-rough.md`, capabilities 244 to 246,
// acceptance 271, 272 and 274) on the generated maps, roughed with the
// maintainer's settings. The independent measure is the simulation:
// each run's own toolpath cut as wide as its bit and twice its Leave
// across, so the skin it leaves counts as reached, as the read-out
// counts it.

/// The longest the read-out, or one bit's share, may take on the dense
/// shore in a test build, s (capability 246).
const REACH_BOUND_S: f64 = 20.0;

/// The grid the reach is checked on, mm.
const REACH_CELL_MM: f64 = 0.1;

/// The stock after the first `runs` runs of `project`'s build, each cut
/// as wide as its tool and twice `leave_mm`.
fn simulated(project: &Project, runs: usize, leave_mm: f64) -> dc_job::sim::Heightfield {
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    let mut generated = built.generated.unwrap();
    for run in &mut generated {
        run.tool.diameter_mm += 2.0 * leave_mm;
    }
    let planned =
        dc_job::simulate::plan(project, &generated, &dc_job::EstimateConfig::default()).unwrap();
    let board = &planned.boards[0];
    let grid = dc_job::sim::Grid::of(
        board.width_mm,
        board.height_mm,
        dc_job::sim::CellSpec::CellMm(REACH_CELL_MM),
    )
    .unwrap();
    let stock = dc_job::sim::Heightfield::uncut(grid, board.thickness_mm).unwrap();
    let all = board.sim_runs();
    match dc_job::sim::build(stock, &all[..runs], 0, &mut |_, _| {}, &mut |_| true).unwrap() {
        dc_job::sim::Outcome::Finished(field) => field,
        dc_job::sim::Outcome::Stopped => panic!("not told to stop"),
    }
}

/// Whether each cell of `field` on a page stands more than `leave_mm`
/// and 0.05 mm over the surface; `None` for a cell off every page.
fn standing_on_page(
    field: &dc_job::sim::Heightfield,
    models: &[Placed],
    leave_mm: f64,
) -> Vec<Option<bool>> {
    let grid = *field.grid();
    let mut out = Vec::new();
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let p = grid.centre(i, j);
            out.push(
                on_page(models, p, 0.0)
                    .map(|_| field.z_mm(i, j).unwrap() > surface_mm(models, p) + leave_mm + 0.05),
            );
        }
    }
    out
}

/// How long the read-out and each bit's share took on one map, s.
struct Timed {
    unreached_s: f64,
    shares_s: Vec<(f64, f64)>,
}

/// Acceptance 271 and 272 on one map, `inverted` or not, roughed with
/// the maintainer's settings: the area the rough leaves unreached on the
/// page is the area of the cells the simulation leaves standing there
/// after the rough, within 5 % and half a cell along its every edge; and
/// for each of `bits` (end mill diameters), the share predicted is the
/// share of those cells its rest rough, as *Add rest rough* makes it,
/// built and cut after the rough, lowers, within two points.
fn reach_on(name: &str, svg: &str, size: (f64, f64), inverted: bool, bits: &[f64]) -> Timed {
    let rough = Rough {
        inverted,
        ..Rough::reported()
    };
    let leave_mm = rough.leave_mm;
    let project = roughed(svg, size, &[(0.0, 0.0)], &rough);
    let models = placed(&project, size);
    let Operation::SurfaceRough(big) = project.operations[0].clone() else {
        panic!("the rough is first");
    };
    let started = std::time::Instant::now();
    let base = dc_job::reach::surface_unreached(&project, &big, &mut || false)
        .unwrap()
        .expect("not stopped");
    let unreached_s = started.elapsed().as_secs_f64();
    let page: Vec<dc_geometry::Region> = models
        .iter()
        .flat_map(|m| {
            let rect = dc_geometry::Polyline::rect(
                m.page.0,
                m.page.1.x - m.page.0.x,
                m.page.1.y - m.page.0.y,
            );
            dc_geometry::nest(vec![dc_geometry::Contour::new(rect).unwrap()])
                .unwrap()
                .0
        })
        .collect();
    let on_page = dc_geometry::intersection(&base.regions, &page, 1e-4);
    let worked_mm2 = dc_geometry::area_mm2(&on_page);
    let edges_mm: f64 = on_page
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| c.polyline().length_mm())
        .sum();
    let before = standing_on_page(&simulated(&project, 1, leave_mm), &models, leave_mm);
    let stood = before.iter().filter(|s| **s == Some(true)).count() as f64;
    let simulated_mm2 = stood * REACH_CELL_MM * REACH_CELL_MM;
    let slack_mm2 = 0.05 * worked_mm2 + 0.5 * REACH_CELL_MM * edges_mm;
    assert!(
        (simulated_mm2 - worked_mm2).abs() <= slack_mm2,
        "{name}: worked out {worked_mm2:.1} mm² on the page, simulated {simulated_mm2:.1} mm² (± {slack_mm2:.1})"
    );
    let mut shares_s = Vec::new();
    for (k, diameter_mm) in bits.iter().enumerate() {
        let tool = dc_project::Tool {
            id: ToolId::new(format!("t{}", 20 + k)),
            name: format!("{diameter_mm} mm end mill"),
            diameter_mm: *diameter_mm,
            ..project.tools[0].clone()
        };
        let rest = dc_job::reach::rest_rough_of(&big, &tool.id, dc_project::OperationId::new("o9"));
        let started = std::time::Instant::now();
        let predicted =
            dc_job::reach::rest_reach_share(&project, &rest, &tool, &base, &mut || false)
                .unwrap()
                .expect("not stopped");
        shares_s.push((*diameter_mm, started.elapsed().as_secs_f64()));
        let mut built = project.clone();
        built.tools.push(tool);
        built.operations.push(Operation::SurfaceRough(rest));
        let after = standing_on_page(&simulated(&built, 2, leave_mm), &models, leave_mm);
        let lowered = before
            .iter()
            .zip(&after)
            .filter(|(b, a)| **b == Some(true) && **a == Some(false))
            .count() as f64;
        let measured = lowered / stood;
        assert!(
            (predicted - measured).abs() <= 0.02,
            "{name}, {diameter_mm} mm: predicted {:.1} %, built {:.1} %",
            predicted * 100.0,
            measured * 100.0
        );
    }
    Timed {
        unreached_s,
        shares_s,
    }
}

/// Acceptance 271, 272 and 274 on the dense shore (a level's outline over
/// 11,000 sides) going down, and on the sweep's channels 0.4, 0.9, 1.5
/// and 2.5 times the 1/4 in end mill wide going up (inlets between
/// raised strips): the read-out and each share agree with the
/// simulation, and on the dense shore each takes at most
/// [`REACH_BOUND_S`].
#[test]
fn what_is_left_and_what_a_bit_reaches_agree_with_the_simulation() {
    let bits = [3.175, 2.0, 1.5875, 1.0];
    let (svg, size) = dense_shore();
    let dense = reach_on("dense shore", &svg, size, true, &bits);
    assert!(
        dense.unreached_s <= REACH_BOUND_S,
        "the read-out took {:.1} s",
        dense.unreached_s
    );
    for (diameter_mm, share_s) in &dense.shares_s {
        assert!(
            *share_s <= REACH_BOUND_S,
            "the {diameter_mm} mm share took {share_s:.1} s"
        );
    }
    let (svg, size) = channel_map_with(7, 6.35, [0.4, 0.9, 1.5, 2.5]);
    reach_on("channels", &svg, size, false, &bits);
}

/// A rest rough with no Leave across exports, and its moves keep to
/// the material: the dense shore going down, roughed with the
/// maintainer's settings but leaving 0 mm each way, and rest roughed
/// (as *Add rest rough* makes it) with a 1/8 in and a 1 mm end mill,
/// builds through the export safety pass. Each, and the 2 mm and
/// 1/16 in between, was refused by S37 at about Z 11.65, "outside what
/// it cuts at that height" (2026-12-12), and built with 0.32 mm: two of
/// a level's tool-center regions either side of a pinch, 0.04 mm apart,
/// grew into each other, and a move along one starting in the other's
/// margin was read against the other alone. The rest's moves: nothing
/// below the map's floor (no leave), every cut at the tool's feed or
/// plunge rate, every straight drop at the plunge rate, no rapid across
/// below the stock top, and the written program no deeper than the
/// map's Depth.
#[test]
fn a_rest_rough_leaving_nothing_across_exports_on_the_dense_shore() {
    let (svg, size) = dense_shore();
    let rough = Rough {
        leave_mm: 0.0,
        ..Rough::reported()
    };
    let project = roughed(&svg, size, &[(0.0, 0.0)], &rough);
    let Operation::SurfaceRough(big) = project.operations[0].clone() else {
        panic!("the rough is first");
    };
    let floor_mm = THICKNESS_MM - DEPTH_MM;
    for (k, diameter_mm) in [3.175, 1.0].into_iter().enumerate() {
        let tool = dc_project::Tool {
            id: ToolId::new(format!("t{}", 20 + k)),
            name: format!("{diameter_mm} mm end mill"),
            diameter_mm,
            ..project.tools[0].clone()
        };
        let (feed, plunge) = (tool.feed_mm_min.unwrap(), tool.plunge_mm_min.unwrap());
        let rest = dc_job::reach::rest_rough_of(&big, &tool.id, dc_project::OperationId::new("o9"));
        let mut built = project.clone();
        built.tools.push(tool);
        built.operations.push(Operation::SurfaceRough(rest));
        let result = dc_job::build(&built, ProgramSplit::ProjectDefault, DATE);
        assert!(
            result.findings.errors.is_empty(),
            "{diameter_mm} mm: {:?}",
            result.findings.errors
        );
        let generated = result.generated.unwrap();
        let moves = &generated
            .iter()
            .find(|g| g.op.id().as_str() == "o9")
            .unwrap()
            .toolpath
            .moves;
        assert!(
            moves.iter().any(dc_cam::Move::is_cut),
            "{diameter_mm} mm: the rest cuts nothing"
        );
        assert!(
            moves.first().unwrap().is_rapid() && moves[0].to.z >= THICKNESS_MM,
            "{diameter_mm} mm: the rest starts at {:?}",
            moves[0]
        );
        for pair in moves.windows(2) {
            let [from, to] = pair else { unreachable!() };
            let at = to.to;
            assert!(
                at.z >= floor_mm - 1e-9,
                "{diameter_mm} mm: down to {at:?}, under the floor {floor_mm}"
            );
            if to.is_rapid() {
                assert!(
                    from.to.z.min(at.z) >= THICKNESS_MM
                        || from.to.xy().distance_to(at.xy()) <= 1e-9,
                    "{diameter_mm} mm: a rapid across below the top to {at:?}"
                );
            } else if to.is_cut() {
                let rate = to.feed_mm_min.unwrap();
                assert!(
                    (plunge..=feed).contains(&rate),
                    "{diameter_mm} mm: a cut at {rate} mm/min to {at:?}"
                );
                if at.z < from.to.z - 1e-9 && from.to.xy().distance_to(at.xy()) <= 1e-9 {
                    assert!(
                        (rate - plunge).abs() <= 1e-9,
                        "{diameter_mm} mm: a drop at {rate} mm/min to {at:?}"
                    );
                }
            }
        }
        let lowest = result
            .programs
            .iter()
            .flat_map(|p| cutting_ends(&p.text))
            .map(|[_, _, z]| z)
            .fold(f64::INFINITY, f64::min);
        assert!(
            lowest >= -DEPTH_MM - WRITTEN_MM,
            "{diameter_mm} mm: written down to {lowest}"
        );
    }
}
