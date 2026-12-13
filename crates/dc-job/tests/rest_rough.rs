// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Rest roughing on a generated map (`docs/specs/phase-7/rest-rough.md`,
//! acceptance 249 to 257): a contour heightmap 160 × 120 mm going down
//! from an 18 mm stock's top, a basin 4 mm deep with coves off its two
//! long shores, each cove 0.4, 0.9, 1.5 or 2.5 times the 6.35 mm end
//! mill's diameter wide and 4, 8 or 12 mm deep, about 1 % of the map
//! too narrow for that mill. It is roughed with the 6.35 mm end mill,
//! then rest roughed with a 3.175 mm one, 0.3 mm left each way on both.
//! The generated toolpaths are made once for the file and shared.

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
use dc_geometry::Point;
use dc_import::contour::read_regions;
use dc_job::model::{ContourChoice, ContourFile, add, place_contour};
use dc_job::sim::{CellSpec, Grid, Heightfield, Outcome, build};
use dc_job::simulate::plan;
use dc_job::{EmitOp, EstimateConfig, ProgramSplit, Toolpath};
use dc_project::test_support::{sample_project, sample_surface_rough};
use dc_project::{
    Board, Boundary, ClearanceStrategy, Operation, OperationId, PostProcessorRef, Project,
    SurfaceOrder, SurfaceRoughOp, Tool, ToolId,
};
use std::fmt::Write as _;
use std::sync::OnceLock;

const THICKNESS_MM: f64 = 18.0;

/// The big end mill's diameter, mm.
const BIG_MM: f64 = 6.35;

/// The small end mill's diameter, mm.
const SMALL_MM: f64 = 3.175;

/// What both roughs leave, across and down, mm.
const LEAVE_MM: f64 = 0.3;

/// How far the stock reaches past the page on every side, mm.
const MARGIN_MM: f64 = 10.0;

/// The page, mm.
const PAGE_MM: (f64, f64) = (160.0, 120.0);

/// The basin, page coordinates (Y up), mm: 4 mm deep.
const BASIN: (f64, f64, f64, f64) = (15.0, 25.0, 145.0, 95.0);

/// The grid the stock is simulated on, mm.
const CELL_MM: f64 = 0.15;

/// One cove: from `x0`, `width_mm` wide, off the basin's upper shore
/// (`upper`) or its lower one, `depth_mm` below the stock's top. It
/// reaches 2 mm into the basin and 6 mm into the land.
#[derive(Debug, Clone, Copy)]
struct Cove {
    x0: f64,
    width_mm: f64,
    upper: bool,
    depth_mm: f64,
}

impl Cove {
    /// Its rectangle, page coordinates: (x0, y0, x1, y1).
    fn rect(self) -> (f64, f64, f64, f64) {
        let (y0, y1) = if self.upper {
            (BASIN.3 - 2.0, BASIN.3 + 6.0)
        } else {
            (BASIN.1 - 6.0, BASIN.1 + 2.0)
        };
        (self.x0, y0, self.x0 + self.width_mm, y1)
    }
}

/// The twelve coves: every width at every depth, six on each shore.
fn coves() -> Vec<Cove> {
    let widths = [0.4, 0.9, 1.5, 2.5].map(|f| f * BIG_MM);
    let upper: Vec<(f64, f64)> = widths
        .iter()
        .map(|w| (*w, 4.0))
        .chain([(widths[0], 8.0), (widths[1], 8.0)])
        .collect();
    let lower: Vec<(f64, f64)> = [(widths[2], 8.0), (widths[3], 8.0)]
        .into_iter()
        .chain(widths.iter().map(|w| (*w, 12.0)))
        .collect();
    let mut out = Vec::new();
    for (list, on_upper) in [(upper, true), (lower, false)] {
        let total: f64 = list.iter().map(|(w, _)| w).sum();
        let gap = (BASIN.2 - BASIN.0 - total) / (list.len() + 1) as f64;
        let mut x = BASIN.0 + gap;
        for (width_mm, depth_mm) in list {
            out.push(Cove {
                x0: x,
                width_mm,
                upper: on_upper,
                depth_mm,
            });
            x += width_mm + gap;
        }
    }
    out
}

/// The map's surface over `p` (page coordinates), mm above the stock
/// bottom: the deepest region painted over it.
fn surface_mm(p: Point) -> f64 {
    let inside =
        |(x0, y0, x1, y1): (f64, f64, f64, f64)| p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1;
    let deepest = coves()
        .into_iter()
        .filter(|c| inside(c.rect()))
        .map(|c| c.depth_mm)
        .fold(if inside(BASIN) { 4.0 } else { 0.0 }, f64::max);
    THICKNESS_MM - deepest
}

/// The surface grown by the leaves over `p`: the highest within
/// [`LEAVE_MM`] of it, raised by the leave.
fn kept_mm(p: Point) -> f64 {
    let around = (0..16).flat_map(|k| {
        let a = f64::from(k) * std::f64::consts::TAU / 16.0;
        [LEAVE_MM, LEAVE_MM / 2.0].map(|r| Point::new(p.x + r * a.cos(), p.y + r * a.sin()))
    });
    std::iter::once(p)
        .chain(around)
        .map(surface_mm)
        .fold(f64::NEG_INFINITY, f64::max)
        + LEAVE_MM
}

/// A rectangle as a closed SVG path on the page (SVG's Y goes down).
fn rect_path((x0, y0, x1, y1): (f64, f64, f64, f64)) -> String {
    let h = PAGE_MM.1;
    let mut d = String::new();
    let _ = write!(
        d,
        "M{x0:.4} {:.4} L{x1:.4} {:.4} L{x1:.4} {:.4} L{x0:.4} {:.4} Z",
        h - y0,
        h - y0,
        h - y1,
        h - y1
    );
    d
}

/// The map as an SVG page: the page, then the basin and the 4 mm coves
/// as one path, then the 8 mm coves, then the 12 mm ones.
fn map_svg() -> String {
    let (w, h) = PAGE_MM;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n<rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"#808080\"/>\n"
    );
    for (k, depth_mm) in [4.0, 8.0, 12.0].into_iter().enumerate() {
        let mut d = if k == 0 {
            rect_path(BASIN)
        } else {
            String::new()
        };
        for cove in coves()
            .into_iter()
            .filter(|c| (c.depth_mm - depth_mm).abs() < 1e-9)
        {
            d.push(' ');
            d.push_str(&rect_path(cove.rect()));
        }
        let colour = 0x10_30_70 + 0x10_10_20 * k;
        let _ = writeln!(
            svg,
            "<path fill=\"#{colour:06x}\" fill-rule=\"nonzero\" d=\"{}\"/>",
            d.trim()
        );
    }
    svg.push_str("</svg>\n");
    svg
}

/// The small end mill, `t9`.
fn small_tool(project: &Project) -> Tool {
    Tool {
        id: ToolId::new("t9"),
        name: "3.175 mm end mill".into(),
        diameter_mm: SMALL_MM,
        ..project.tools[0].clone()
    }
}

/// The map on its stock with the big rough `o1` and, with `rest`, its
/// rest `o2` with the small end mill, cut `order` with `clearance`.
fn map_project(rest: bool, order: SurfaceOrder, clearance: ClearanceStrategy) -> Project {
    let (read, _) = read_regions(map_svg().as_bytes(), 0).unwrap();
    let mut project = sample_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = PAGE_MM.0 + 2.0 * MARGIN_MM;
    project.stock.height_mm = PAGE_MM.1 + 2.0 * MARGIN_MM;
    project.stock.thickness_mm = Some(THICKNESS_MM);
    project.tools[0].diameter_mm = BIG_MM;
    let small = small_tool(&project);
    project.tools.push(small);
    let placed = place_contour(
        &project,
        &[ContourFile {
            name: "coves.svg".into(),
            read,
            source: None,
        }],
        &ContourChoice {
            name: "Coves".into(),
            group_by: None,
            top_mm: 0.0,
            depth_mm: 12.0,
            inverted: true,
            margin_mm: 0.0,
            rest: None,
            width_mm: None,
        },
    )
    .unwrap();
    project = add(&project, &placed).unwrap();
    let instance = project.instances.last_mut().unwrap();
    instance.transform = instance
        .transform
        .then(dc_geometry::Transform::translate(MARGIN_MM, MARGIN_MM));
    let targets: Vec<_> = project.instances.iter().map(|i| i.id.clone()).collect();
    let rough = SurfaceRoughOp {
        id: OperationId::new("o1"),
        name: "Rough".into(),
        targets,
        tool: ToolId::new("t1"),
        step_down_mm: Some(BIG_MM),
        step_over_fraction: Some(0.4),
        clearance,
        order,
        leave_radial_mm: LEAVE_MM,
        leave_axial_mm: LEAVE_MM,
        boundary: Boundary::ToModelEdge,
        ..sample_surface_rough()
    };
    project
        .operations
        .push(Operation::SurfaceRough(rough.clone()));
    if rest {
        project
            .operations
            .push(Operation::SurfaceRough(SurfaceRoughOp {
                id: OperationId::new("o2"),
                name: "Rough rest".into(),
                tool: ToolId::new("t9"),
                step_down_mm: Some(SMALL_MM),
                rest_of: Some(OperationId::new("o1")),
                ..rough
            }));
    }
    project
}

/// The map's project with its rest, by area with offset rings, and what
/// it generates: made once for the file.
fn shared() -> &'static (Project, Vec<EmitOp>) {
    static SHARED: OnceLock<(Project, Vec<EmitOp>)> = OnceLock::new();
    SHARED.get_or_init(|| {
        let project = map_project(true, SurfaceOrder::ByArea, ClearanceStrategy::Offset);
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(
            built.findings.errors.is_empty(),
            "{:?}",
            built.findings.errors
        );
        (project, built.generated.expect("no error, so generated"))
    })
}

/// The toolpath of operation `id` in `generated`.
fn toolpath_of<'a>(generated: &'a [EmitOp], id: &str) -> &'a Toolpath {
    &generated
        .iter()
        .find(|e| e.op.id().as_str() == id)
        .unwrap()
        .toolpath
}

/// The stock after the first `runs` runs of `generated`.
fn cut(project: &Project, generated: &[EmitOp], runs: usize) -> Heightfield {
    let planned = plan(project, generated, &EstimateConfig::default()).unwrap();
    let board = planned.board(Board::Female).unwrap();
    let grid = Grid::of(board.width_mm, board.height_mm, CellSpec::CellMm(CELL_MM)).unwrap();
    let stock = Heightfield::uncut(grid, board.thickness_mm).unwrap();
    let all = board.sim_runs();
    match build(stock, &all[..runs], 0, &mut |_, _| {}, &mut |_| true).unwrap() {
        Outcome::Finished(field) => field,
        Outcome::Stopped => panic!("not told to stop"),
    }
}

/// Every cell of `field` with its center on the page (page coordinates)
/// and its height.
fn cells(field: &Heightfield) -> Vec<(Point, f64)> {
    let grid = *field.grid();
    let heights = field.heights();
    let mut out = Vec::with_capacity(heights.len());
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let at = grid.centre(i, j);
            let p = Point::new(at.x - MARGIN_MM, at.y - MARGIN_MM);
            if p.x < 0.0 || p.y < 0.0 || p.x > PAGE_MM.0 || p.y > PAGE_MM.1 {
                continue;
            }
            out.push((p, heights[(j * grid.nx() + i) as usize]));
        }
    }
    out
}

/// The corners of the map's hollows a round cutter leaves a cusp in:
/// the basin's, each cove's at its far end, and a deeper cove's where it
/// starts inside the basin.
fn inside_corners() -> Vec<Point> {
    let mut out = vec![
        Point::new(BASIN.0, BASIN.1),
        Point::new(BASIN.2, BASIN.1),
        Point::new(BASIN.2, BASIN.3),
        Point::new(BASIN.0, BASIN.3),
    ];
    for cove in coves() {
        let (x0, y0, x1, y1) = cove.rect();
        out.extend(
            [y0, y1]
                .into_iter()
                .flat_map(|y| [Point::new(x0, y), Point::new(x1, y)]),
        );
    }
    out
}

/// Whether `p` is in what a round cutter leaves in the inside corner
/// `corner` of axis-aligned walls: within the square from the corner to
/// the center `reach_mm` from both walls, on some side, more than
/// `cut_mm` and at most `skin_mm` from that center (a cell either way).
fn in_corner_cusp(p: Point, corner: Point, reach_mm: f64, cut_mm: f64, skin_mm: f64) -> bool {
    [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
        .into_iter()
        .any(|(sx, sy): (f64, f64)| {
            let centre = Point::new(corner.x + sx * reach_mm, corner.y + sy * reach_mm);
            let within =
                |v: f64, a: f64, b: f64| v >= a.min(b) - CELL_MM && v <= a.max(b) + CELL_MM;
            within(p.x, corner.x, centre.x)
                && within(p.y, corner.y, centre.y)
                && p.distance_to(centre) > cut_mm - CELL_MM
                && p.distance_to(centre) <= skin_mm + CELL_MM
        })
}

/// Whether `p` lies in a cove narrower than the small end mill fits
/// (0.4 times the big one), grown by `by_mm`.
fn in_narrow_cove(p: Point, by_mm: f64) -> bool {
    coves()
        .into_iter()
        .filter(|c| c.width_mm < 0.5 * BIG_MM)
        .any(|c| {
            let (x0, y0, x1, y1) = c.rect();
            p.x >= x0 - by_mm && p.x <= x1 + by_mm && p.y >= y0 - by_mm && p.y <= y1 + by_mm
        })
}

/// Acceptance 249 and 250 on the map. After the rough alone, material
/// stands in the narrow coves. The rest lowers no cell farther than its
/// diameter from what the rough left (above the surface and the leaves
/// by more than 0.05 mm). After both, material stands only where the
/// small end mill cannot go: in the 0.4× coves, and the cusps its round
/// leaves in an inside corner; the 0.9× coves are cut to their floors.
#[test]
fn the_rest_cuts_only_near_what_was_left_and_leaves_only_what_it_cannot_reach() {
    let (project, generated) = shared();
    let rough = cells(&cut(project, generated, 1));
    let both = cells(&cut(project, generated, 2));
    assert_eq!(rough.len(), both.len());
    let left: Vec<Point> = rough
        .iter()
        .filter(|(p, z)| *z > kept_mm(*p) + 0.05)
        .map(|(p, _)| *p)
        .collect();
    assert!(!left.is_empty(), "the rough left nothing");
    // What was left, by buckets as wide as the reach, so each lowered
    // cell looks only near.
    let reach_mm = SMALL_MM + 2.0 * CELL_MM;
    let bucket = |p: Point| {
        (
            (p.x / reach_mm).floor() as i64,
            (p.y / reach_mm).floor() as i64,
        )
    };
    let mut buckets: std::collections::HashMap<(i64, i64), Vec<Point>> =
        std::collections::HashMap::new();
    for q in &left {
        buckets.entry(bucket(*q)).or_default().push(*q);
    }
    let near_left = |p: Point, within_mm: f64| {
        let (i, j) = bucket(p);
        (i - 1..=i + 1).any(|a| {
            (j - 1..=j + 1).any(|b| {
                buckets
                    .get(&(a, b))
                    .is_some_and(|qs| qs.iter().any(|q| q.distance_to(p) <= within_mm))
            })
        })
    };
    for ((p, before), (_, after)) in rough.iter().zip(&both) {
        if *after < before - 0.01 {
            assert!(
                near_left(*p, reach_mm),
                "the rest lowered {p:?} from {before} to {after}, far from what the rough left"
            );
        }
    }
    // After both: only the 0.4× coves, the cusps the small end mill's
    // round leaves in an inside corner, and the skin the big one leaves
    // round one, which the rest does not take (capability 226).
    let corners = inside_corners();
    let reach = |diameter_mm: f64| diameter_mm / 2.0 + LEAVE_MM;
    let in_cusp = |p: Point| {
        corners
            .iter()
            .any(|c| in_corner_cusp(p, *c, reach(SMALL_MM), SMALL_MM / 2.0, f64::INFINITY))
    };
    let in_skin = |p: Point| {
        corners
            .iter()
            .any(|c| in_corner_cusp(p, *c, reach(BIG_MM), BIG_MM / 2.0, reach(BIG_MM)))
    };
    for (p, z) in &both {
        if *z > kept_mm(*p) + 0.05 {
            assert!(
                in_narrow_cove(*p, CELL_MM) || in_cusp(*p) || in_skin(*p),
                "material {} mm over the surface at {p:?} after both",
                z - kept_mm(*p)
            );
        }
    }
    // The 0.9× coves to their floors, the 0.4× ones keep their stock.
    for cove in coves() {
        let (x0, y0, x1, y1) = cove.rect();
        let middle = Point::new(
            (x0 + x1) / 2.0,
            if cove.upper { y1 - 2.0 } else { y0 + 2.0 },
        );
        let (_, z) = both
            .iter()
            .min_by(|a, b| a.0.distance_to(middle).total_cmp(&b.0.distance_to(middle)))
            .unwrap();
        let floor_mm = THICKNESS_MM - cove.depth_mm + LEAVE_MM;
        if (cove.width_mm / BIG_MM - 0.9).abs() < 1e-9 {
            assert!(*z <= floor_mm + 0.05, "{cove:?}: {z}");
        } else if (cove.width_mm / BIG_MM - 0.4).abs() < 1e-9 {
            assert!(*z >= THICKNESS_MM - 1e-6, "{cove:?}: {z}");
        }
    }
}

/// The length of `toolpath`'s cutting moves, mm, and its time at their
/// feeds, s.
fn cutting(toolpath: &Toolpath) -> (f64, f64) {
    let estimate = dc_gcode::estimate_moves(&toolpath.moves);
    (estimate.feed_mm, estimate.feed_s)
}

/// Acceptance 252: on the map, the rest's cutting length is at most a
/// tenth of a full Surface Rough with its tool and settings, and its
/// time at most 15 %.
#[test]
fn the_rest_is_a_small_part_of_a_second_full_rough() {
    let (project, generated) = shared();
    let rest = toolpath_of(generated, "o2");
    let Operation::SurfaceRough(rest_op) = &project.operations[1] else {
        panic!("o2 is the rest");
    };
    let full = SurfaceRoughOp {
        rest_of: None,
        ..rest_op.clone()
    };
    let (full_path, _) = dc_cam::generate_surface_rough(project, &full).unwrap();
    let (rest_mm, rest_s) = cutting(rest);
    let (full_mm, full_s) = cutting(&full_path);
    assert!(rest_mm > 0.0);
    assert!(
        rest_mm <= 0.1 * full_mm,
        "the rest cuts {rest_mm:.0} mm, a full rough {full_mm:.0} mm"
    );
    assert!(
        rest_s <= 0.15 * full_s,
        "the rest takes {rest_s:.0} s, a full rough {full_s:.0} s"
    );
}

/// Acceptance 253: the rough and its rest pass the export safety pass
/// (S23 to S27 and S37) on GRBL, LinuxCNC and Mach3, by area and by
/// level, with offset rings and raster lines.
#[test]
fn the_rough_and_its_rest_export_on_three_posts_every_way() {
    for clearance in [
        ClearanceStrategy::Offset,
        ClearanceStrategy::Raster { angle_deg: 0.0 },
    ] {
        for order in [SurfaceOrder::ByArea, SurfaceOrder::ByLevel] {
            let project = map_project(true, order, clearance.clone());
            for post in ["grbl", "linuxcnc", "mach3"] {
                let mut on = project.clone();
                on.post_processor = PostProcessorRef::latest(post).unwrap();
                let built = dc_job::build(&on, ProgramSplit::ProjectDefault, DATE);
                assert!(
                    built.findings.errors.is_empty(),
                    "{post}, {order:?}, {clearance:?}: {:?}",
                    built.findings.errors
                );
            }
        }
    }
}

/// Capability 228 (S37): every program that holds the rest says, after
/// its header, which rough must be cut first, and the export's notes
/// (printed by `export`, repeated by the setup sheet) say it too; a
/// program without the rest does not.
#[test]
fn the_program_and_the_notes_name_the_rough_to_cut_first() {
    let (project, _) = shared();
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    let line = "o2 Rough rest assumes o1 Rough was cut first";
    let mut with_rest = 0;
    for program in &built.programs {
        let holds_rest = program.text.contains("Rough rest");
        let says = program.text.lines().filter(|l| l.contains(line)).count();
        if holds_rest {
            with_rest += 1;
            assert_eq!(says, 1, "{}", program.text);
        } else {
            assert_eq!(says, 0, "{}", program.text);
        }
    }
    assert!(with_rest > 0);
    let notes = dc_job::report::notes(project, &[], ProgramSplit::ProjectDefault);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("o2 `Rough rest` assumes o1 `Rough` was cut first")),
        "{notes:?}"
    );
    assert_eq!(
        dc_job::summary::rest_assumptions(project),
        ["o2 `Rough rest` assumes o1 `Rough` was cut first"]
    );
}

/// Capability 247: the slot hint is retired. Nothing the map's build
/// says has its code, and the tiers no longer name it (an unknown code
/// is a warning). The slot it was raised for is `dc-cam`'s
/// `a_slot_barely_wider_than_the_mill_is_cut_with_no_hint`.
#[test]
fn no_build_says_rest_rough_slots() {
    let (project, _) = shared();
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built
            .findings
            .warnings
            .iter()
            .all(|w| w.code.as_deref() != Some("rest_rough_slots")),
        "{:?}",
        built.findings.warnings
    );
    assert_eq!(
        dc_job::Tier::of_warning_code("rest_rough_slots"),
        dc_job::Tier::Warning,
        "no longer a code the tiers name"
    );
}

/// Capability 230 and acceptance 255 on the map: a chain of three, the
/// 1/16 in end mill resting on the 1/8 in rest, exports through the
/// safety pass (S23 to S27 and S37) and cuts something, and after all
/// three the 0.4× coves (2.54 mm, wider than the 1/16 in bit and its
/// leave) are cut to their floors.
#[test]
fn a_chain_of_three_exports_and_reaches_the_narrowest_coves() {
    let mut project = map_project(true, SurfaceOrder::ByArea, ClearanceStrategy::Offset);
    let smaller = Tool {
        id: ToolId::new("t10"),
        name: "1/16 end mill".into(),
        diameter_mm: SMALL_MM / 2.0,
        step_down_mm: Some(1.0),
        ..small_tool(&project)
    };
    project.tools.push(smaller);
    let Operation::SurfaceRough(rest) = project.operations[1].clone() else {
        panic!("o2 is the rest");
    };
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            id: OperationId::new("o3"),
            name: "Rough rest 2".into(),
            tool: ToolId::new("t10"),
            step_down_mm: Some(1.0),
            rest_of: Some(OperationId::new("o2")),
            ..rest
        }));
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    let generated = built.generated.expect("no error, so generated");
    let (last_mm, _) = cutting(toolpath_of(&generated, "o3"));
    assert!(last_mm > 0.0, "the 1/16 in rest cuts nothing");
    let all = cells(&cut(&project, &generated, 3));
    for cove in coves().into_iter().filter(|c| c.width_mm < 0.5 * BIG_MM) {
        let (x0, y0, x1, y1) = cove.rect();
        let middle = Point::new(
            (x0 + x1) / 2.0,
            if cove.upper { y1 - 2.0 } else { y0 + 2.0 },
        );
        let (_, z) = all
            .iter()
            .min_by(|a, b| a.0.distance_to(middle).total_cmp(&b.0.distance_to(middle)))
            .unwrap();
        let floor_mm = THICKNESS_MM - cove.depth_mm + LEAVE_MM;
        assert!(*z <= floor_mm + 0.05, "{cove:?}: {z}");
    }
}

/// The two-sided fixture's ball, roughed and finished from both faces
/// and held by its four model tabs, with a 3.175 mm rest rough `o9` of
/// the top's rough `o2` right after it, cut with `boundary`; with the
/// model's tabs or without.
fn two_sided_with_rest(boundary: dc_project::Boundary, tabs: bool) -> Project {
    let mut project = dc_project::test_support::two_sided_project();
    if !tabs {
        // No tabs, and the ball stands on the stock's bottom: a cut
        // beside it to its floor reaches the bottom.
        project.model_tabs.clear();
        project.instances[0].z_bottom_mm = Some(0.0);
    }
    let at = project
        .operations
        .iter()
        .position(|o| o.id().as_str() == "o2")
        .unwrap();
    let Operation::SurfaceRough(rough) = project.operations[at].clone() else {
        panic!("o2 is the top's rough");
    };
    project.operations.insert(
        at + 1,
        Operation::SurfaceRough(SurfaceRoughOp {
            id: OperationId::new("o9"),
            name: "Rough the top rest".into(),
            tool: dc_project::ToolId::new("t2"),
            rest_of: Some(rough.id.clone()),
            order: SurfaceOrder::ByArea,
            boundary,
            ..rough
        }),
    );
    project
}

/// Rest roughing in a project cut from two sides whose part is held by
/// model tabs (rest-rough spec, capability 230; twins-and-through,
/// capabilities 233–237, S29): the ball, its tabs and a rest rough of
/// the top's rough build with no error on every post, and the
/// never-loose check holds the ball. The check reads the rest rough's
/// own cut: with the tabs gone and the ball on the stock's bottom, a
/// rest rough over the whole stock frees it, earlier in cut order than
/// the operations without it do (its rough stops at the model's edge).
#[test]
fn a_rest_rough_in_a_two_sided_project_keeps_the_part_held() {
    let held = two_sided_with_rest(dc_project::Boundary::ToModelEdge, true);
    for post in ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"] {
        let mut on = held.clone();
        on.post_processor = dc_project::PostProcessorRef::latest(post).expect("bundled");
        let built = dc_job::build(&on, ProgramSplit::ProjectDefault, DATE);
        assert!(
            !built.findings.has_errors(),
            "{post}: {:?}",
            built.findings.errors
        );
        assert!(
            built.programs.iter().any(|p| p
                .text
                .contains("o9 Rough the top rest assumes o2 Rough the top was cut first")),
            "{post}: the rest's program names its rough"
        );
    }
    let holding = dc_cam::surface::holding(&held).unwrap();
    let ball = holding
        .iter()
        .find(|h| h.instance.as_str() == "i1")
        .expect("the ball is asked");
    assert_eq!(ball.freed_by, None, "{ball:?}");

    let order = |project: &Project, id: &OperationId| {
        let (top, bottom): (Vec<_>, Vec<_>) = project
            .operations
            .iter()
            .partition(|o| o.face() == dc_project::Face::Top);
        top.into_iter()
            .chain(bottom)
            .position(|o| o.id() == id)
            .unwrap()
    };
    let freed = |project: &Project| {
        dc_cam::surface::holding(project)
            .unwrap()
            .into_iter()
            .find(|h| h.instance.as_str() == "i1")
            .and_then(|h| h.freed_by)
    };
    let mut plain = two_sided_with_rest(dc_project::Boundary::ToModelEdge, false);
    plain.operations.retain(|o| o.id().as_str() != "o9");
    let whole = two_sided_with_rest(dc_project::Boundary::WholeStock, false);
    let plain_freed = freed(&plain).expect("without tabs the ball is freed");
    let whole_freed = freed(&whole).expect("without tabs the ball is freed");
    assert!(
        whole_freed.as_str() == "o9" && order(&whole, &whole_freed) < order(&whole, &plain_freed),
        "the rest rough over the whole stock frees the ball sooner: {whole_freed} before {plain_freed}"
    );
}

// What a rough leaves unreached and what a smaller bit would reach of it
// (`docs/specs/phase-7/rest-rough.md`, capabilities 244 and 245,
// acceptance 271 and 272), on the map. The independent measure is the
// simulation: each run's own toolpath cut as wide as its bit and twice
// its Leave across, so the skin it leaves counts as reached, as the
// read-out counts it.

/// The map with its rough `o1` alone.
fn rough_map() -> Project {
    map_project(false, SurfaceOrder::ByArea, ClearanceStrategy::Offset)
}

/// Surface Rough `id` of `project`.
fn rough_op(project: &Project, id: &str) -> SurfaceRoughOp {
    project
        .operations
        .iter()
        .find_map(|o| match o {
            Operation::SurfaceRough(r) if r.id.as_str() == id => Some(r.clone()),
            _ => None,
        })
        .unwrap()
}

/// Whether each cell on the page stands more than the leave and
/// 0.05 mm over the surface after the first `runs` runs of `project`'s
/// build, each cut as wide as its reach.
fn standing(project: &Project, runs: usize) -> Vec<bool> {
    let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
    assert!(
        built.findings.errors.is_empty(),
        "{:?}",
        built.findings.errors
    );
    let mut generated = built.generated.expect("no error, so generated");
    for run in &mut generated {
        run.tool.diameter_mm += 2.0 * LEAVE_MM;
    }
    cells(&cut(project, &generated, runs))
        .into_iter()
        .map(|(p, z)| z > surface_mm(p) + LEAVE_MM + 0.05)
        .collect()
}

/// The length of every edge of `regions`, mm.
fn perimeter_mm(regions: &[dc_geometry::Region]) -> f64 {
    regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| c.polyline().length_mm())
        .sum()
}

/// An end mill `id` like the small one, `diameter_mm` across.
fn end_mill(project: &Project, id: &str, diameter_mm: f64) -> Tool {
    Tool {
        id: ToolId::new(id),
        name: format!("{diameter_mm} mm end mill"),
        diameter_mm,
        ..small_tool(project)
    }
}

/// Acceptance 271 on the map: what the rough leaves unreached, worked
/// out from the project, has the area the simulation finds standing
/// after the rough within 5 % and half a cell along its every edge; the
/// middle of a 0.4× and a 0.9× cove is unreached, of a 1.5× and a 2.5×
/// one is not.
#[test]
fn what_a_rough_leaves_unreached_is_what_stands_after_it() {
    let project = rough_map();
    let rough = rough_op(&project, "o1");
    let unreached = dc_job::reach::surface_unreached(&project, &rough, &mut || false)
        .unwrap()
        .expect("not stopped");
    let left = standing(&project, 1);
    let simulated_mm2 = left.iter().filter(|s| **s).count() as f64 * CELL_MM * CELL_MM;
    let slack_mm2 = 0.05 * unreached.area_mm2 + 0.5 * CELL_MM * perimeter_mm(&unreached.regions);
    assert!(
        (simulated_mm2 - unreached.area_mm2).abs() <= slack_mm2,
        "worked out {:.1} mm², simulated {simulated_mm2:.1} mm² (± {slack_mm2:.1})",
        unreached.area_mm2
    );
    let on_stock = |p: Point| Point::new(p.x + MARGIN_MM, p.y + MARGIN_MM);
    for cove in coves() {
        let (x0, y0, x1, y1) = cove.rect();
        let middle = on_stock(Point::new(
            (x0 + x1) / 2.0,
            if cove.upper { y1 - 2.0 } else { y0 + 2.0 },
        ));
        let inside = unreached.regions.iter().any(|r| r.contains_point(middle));
        assert_eq!(
            inside,
            cove.width_mm < BIG_MM,
            "{cove:?}: the middle is {}unreached",
            if inside { "" } else { "not " }
        );
    }
}

/// Acceptance 272 on the map: for 3.175, 2, 1.5875 and 1 mm end mills,
/// the share of what the rough left that a rest rough of it would
/// reach, worked out before that rest rough is made, is the share of the
/// cells standing after the rough that building it, as *Add rest rough*
/// makes it, and cutting it after the rough lowers, within two points.
#[test]
fn the_share_a_bit_would_reach_is_what_its_rest_rough_reaches() {
    let project = rough_map();
    let rough = rough_op(&project, "o1");
    let base = dc_job::reach::surface_unreached(&project, &rough, &mut || false)
        .unwrap()
        .expect("not stopped");
    let before = standing(&project, 1);
    let stood = before.iter().filter(|s| **s).count() as f64;
    let mut shares = Vec::new();
    for (id, diameter_mm) in [("t20", 3.175), ("t21", 2.0), ("t22", 1.5875), ("t23", 1.0)] {
        let tool = end_mill(&project, id, diameter_mm);
        let rest = dc_job::reach::rest_rough_of(&rough, &tool.id, OperationId::new("o2"));
        let predicted =
            dc_job::reach::rest_reach_share(&project, &rest, &tool, &base, &mut || false)
                .unwrap()
                .expect("not stopped");
        let mut built = project.clone();
        built.tools.push(tool);
        built.operations.push(Operation::SurfaceRough(rest));
        let after = standing(&built, 2);
        let lowered = before
            .iter()
            .zip(&after)
            .filter(|(b, a)| **b && !**a)
            .count() as f64;
        let measured = lowered / stood;
        assert!(
            (predicted - measured).abs() <= 0.02,
            "{diameter_mm} mm: predicted {:.1} %, built {:.1} %",
            predicted * 100.0,
            measured * 100.0
        );
        shares.push(predicted);
    }
    assert!(
        shares.windows(2).all(|w| w[0] <= w[1] + 1e-9),
        "a smaller bit reaches no less: {shares:?}"
    );
}
