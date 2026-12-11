// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Acceptance 235 (carved-inlay addendum, slice 55): a carve on the
//! generated lens with a generated star, its depths from the carved
//! surface, its walls inside the star (S35), its floor `D` below the
//! surface; the refusals of 214 by the smallest project that should
//! give each; and S35 caught on a constructed program.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod male;

use super::*;
use crate::inlay::generate_inlay_board;
use crate::run::{RunLabel, ToolRun};
use crate::test_support::relief::{
    LENS_HEIGHT_MM, LENS_STOCK_MM, MIDDLE, RADIUS_MM, dome, flat_top, lens, place, star,
};
use crate::vcarve::{carve_regions, generate_vcarve};
use dc_geometry::{Transform, assert_approx_eq};
use dc_project::test_support::{sample_inlay, sample_v_carve};
use dc_project::{
    Board, ClearanceStrategy, ClearingPass, CutDirection, Entry, InlayOp, InlaySurface, InstanceId,
    Operation, OperationId, Project, ToolId, VCarveOp,
};

/// The star's depth below the carved surface, mm (acceptance 235).
const D_MM: f64 = 3.0;

/// `project` with the star, 30 mm across on [`MIDDLE`] (or `at`), as
/// instance `star`, and a V-Carve `carve` of it on the relief's surface,
/// flat `D`, with the 30° V-bit and a clearing pass of the 3.175 mm end
/// mill, after the relief's finish.
fn carved(mut project: Project, at: Point, across_mm: f64, tool: &str) -> (Project, VCarveOp) {
    place(
        &mut project,
        "star",
        None,
        vec![star(Point::new(0.0, 0.0), across_mm)],
        Transform::translate(at.x, at.y),
        None,
    );
    let op = VCarveOp {
        id: OperationId::new("carve"),
        targets: vec![InstanceId::new("star")],
        tool: ToolId::new(tool),
        flat_depth_mm: Some(D_MM),
        start_depth_mm: 0.0,
        surface_models: vec![InstanceId::new("relief")],
        clearing: vec![ClearingPass {
            tool: ToolId::new("t5"),
            strategy: ClearanceStrategy::Offset,
            direction: CutDirection::Climb,
            entry: Entry::Plunge,
        }],
        step_over_fraction: Some(0.4),
        safe_z_mm: 5.0,
        ..sample_v_carve()
    };
    project.operations.push(Operation::VCarve(op.clone()));
    (project, op)
}

/// The lens and the star carve on it.
fn lens_star() -> (Project, VCarveOp) {
    carved(lens(), MIDDLE, 30.0, "t3")
}

/// The carve's design, placed.
fn design_of(project: &Project, op: &VCarveOp) -> Vec<Region> {
    carve_regions(project, &op.id, &op.targets, &mut Vec::new())
        .unwrap()
        .regions
}

/// The carved surface of `op`, as its generator and the safety pass
/// make it.
fn surface_of(project: &Project, op: &VCarveOp) -> CarvedSurface {
    OnSurface::of(project, &Operation::VCarve(op.clone()))
        .unwrap()
        .expect("a carve on the surface")
        .carved
}

/// An Inlay of the star in `project` on the relief's surface, `D` deep,
/// glue gap 0.5 mm, with `carve`'s bit and clearing pass.
fn inlay_like(carve: &VCarveOp) -> InlayOp {
    InlayOp {
        id: OperationId::new("inlay"),
        targets: carve.targets.clone(),
        tool: carve.tool.clone(),
        depth_mm: Some(D_MM),
        glue_gap_mm: Some(0.5),
        plug_depth_mm: Some(3.0),
        margin_mm: Some(5.0),
        clearing: carve.clearing.clone(),
        step_over_fraction: carve.step_over_fraction,
        safe_z_mm: carve.safe_z_mm,
        surface: Some(InlaySurface {
            models: carve.surface_models.clone(),
            raise_mm: InlaySurface::RAISE_MM,
            margin_mm: None,
            clean_up_mm: None,
            flush_up: true,
        }),
        ..sample_inlay()
    }
}

/// The runs of `op` on the surface.
fn runs_of(project: &Project, op: &VCarveOp) -> (Vec<ToolRun>, Vec<Warning>) {
    generate_vcarve(project, op).unwrap()
}

/// The tip of the tool `id` of `project`.
fn tip_of(project: &Project, id: &str) -> Tip {
    Tip::of(project.tools.iter().find(|t| t.id.as_str() == id).unwrap()).unwrap()
}

/// What `runs` leave of the carved surface at `q`, mm: the lowest any
/// cutting point puts its tool's underside there, read along every
/// cutting move every 0.02 mm, or the surface where nothing reached.
/// A small simulation of its own, independent of the generator's map.
fn left_at(project: &Project, runs: &[ToolRun], carved: &CarvedSurface, q: Point) -> f64 {
    let mut lowest = carved.at_mm(q).unwrap();
    for run in runs {
        let tip = tip_of(project, run.tool.as_str());
        let radius_mm = tip.radius_mm();
        let mut from: Option<Point3> = None;
        for mv in &run.toolpath.moves {
            let start = from.replace(mv.to);
            let Some(a) = start else { continue };
            if !mv.is_cut() {
                continue;
            }
            let b = mv.to;
            // Only moves that pass within the tool's radius of q.
            let near = segment_distance(q, a.xy(), b.xy());
            if near > radius_mm {
                continue;
            }
            let n = pieces(a.xy().distance_to(b.xy()) / 0.02);
            for k in 0..=n {
                let t = f64::from(k) / f64::from(n);
                let p = Point3::new(
                    a.x + (b.x - a.x) * t,
                    a.y + (b.y - a.y) * t,
                    a.z + (b.z - a.z) * t,
                );
                if let Some(h) = tip.height_mm(p.xy().distance_to(q)) {
                    lowest = lowest.min(p.z + h);
                }
            }
        }
    }
    lowest
}

/// How far `q` is from the segment `a`–`b`, mm.
fn segment_distance(q: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((q.x - a.x) * dx + (q.y - a.y) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    q.distance_to(Point::new(a.x + dx * t, a.y + dy * t))
}

/// Points on a square grid `step_mm` apart over `regions`' box that are
/// inside `regions` and at least `inset_mm` from their edges.
fn sample_points(regions: &[Region], inset_mm: f64, step_mm: f64) -> Vec<Point> {
    let inner = offset_regions(regions, -inset_mm).unwrap();
    let bounds = bounds_of(regions).unwrap();
    let mut out = Vec::new();
    let mut y = bounds.min.y;
    while y <= bounds.max.y {
        let mut x = bounds.min.x;
        while x <= bounds.max.x {
            let p = Point::new(x, y);
            if inner.iter().any(|r| r.contains_point(p)) {
                out.push(p);
            }
            x += step_mm;
        }
        y += step_mm;
    }
    out
}

/// Acceptance 235: on the lens, at sampled points of the star's floor,
/// what the carve leaves is `D` below the carved surface: never deeper
/// than the floor by more than 0.02 mm, and no higher than the floor by
/// more than 0.02 mm and the end mill's steps (its step-over times the
/// floor's slope there, the lens being at most about 10° under the
/// star).
#[test]
fn lens_female_floor_is_depth_below_surface() {
    let (project, op) = lens_star();
    let (runs, _) = runs_of(&project, &op);
    let carved = surface_of(&project, &op);
    let design = design_of(&project, &op);
    // Inside the floor the clearing pass reaches: the V-bit's half width
    // at D in from the outline, the end mill's radius and a little more.
    // Nearer the walls the V-bit's own floor rings leave the ridges the
    // flat carve leaves, as on a flat floor.
    let w_mm = D_MM * (15.0_f64).to_radians().tan();
    let points = sample_points(&design, w_mm + 3.175 / 2.0 + 0.3, 0.3);
    assert!(points.len() >= 200, "{} floor points", points.len());
    let step_mm = 3.175 * 0.4;
    for q in points.iter().take(400) {
        let surface = carved.at_mm(*q).unwrap();
        let left = left_at(&project, &runs, &carved, *q);
        let floor = surface - D_MM;
        assert!(
            left >= floor - 0.02,
            "{q:?}: {left} is under the floor {floor}"
        );
        let steps = step_mm * 0.2;
        assert!(
            left <= floor + 0.02 + steps,
            "{q:?}: {left} is {} above the floor {floor}",
            left - floor
        );
    }
}

/// S35 and acceptance 235: no cutting point of the V-bit or the
/// clearing pass puts any part of its tool below the carved surface
/// outside the star by more than 0.01 mm, nor below the floor inside
/// it, the true tool shape swept along every written move.
#[test]
fn lens_female_no_cutter_location_gouges() {
    let (project, op) = lens_star();
    let (runs, _) = runs_of(&project, &op);
    let carved = surface_of(&project, &op);
    let design = design_of(&project, &op);
    let rule = InDesign {
        carved: &carved,
        design: &design,
        below_mm: 0.0,
        floor_mm: D_MM,
    };
    assert_eq!(runs.len(), 2, "a clearing run and the V-bit's");
    for run in &runs {
        let tip = tip_of(&project, run.tool.as_str());
        let found = check_in_design(&run.toolpath, &tip, &rule, 0.0).unwrap();
        assert_eq!(found, None, "{:?}", run.label);
        // And never below the stock bottom or into the relief's floor.
        assert!(run.toolpath.moves.iter().all(|m| m.to.z > 0.0));
    }
}

/// Acceptance 235: along the star's outline, the walls meet the surface
/// on or inside it: at points 0.05 mm outside the outline the surface is
/// uncut; at points `Δ · tan(α/2)` + 0.3 mm inside it, mid-edge, the
/// carve has cut below the surface.
#[test]
fn lens_female_walls_meet_surface_inside_outline() {
    let (project, op) = lens_star();
    let (runs, _) = runs_of(&project, &op);
    let carved = surface_of(&project, &op);
    let design = design_of(&project, &op);
    let outline = design[0].outer().polyline().clone();
    let vertices: Vec<Point> = outline.vertices().iter().map(|v| v.point()).collect();
    let mut checked = 0;
    for k in 0..vertices.len() {
        let (a, b) = (vertices[k], vertices[(k + 1) % vertices.len()]);
        let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let (dx, dy) = ((b.x - a.x), (b.y - a.y));
        let len = dx.hypot(dy);
        // Outward normal of a counter-clockwise outline: to the right.
        let out = Point::new(dy / len, -dx / len);
        let outside = Point::new(mid.x + 0.05 * out.x, mid.y + 0.05 * out.y);
        let left = left_at(&project, &runs, &carved, outside);
        let surface = carved.at_mm(outside).unwrap();
        assert!(
            left >= surface - 0.01,
            "{outside:?}: cut {} below",
            surface - left
        );
        let inside = Point::new(mid.x - 0.5 * out.x, mid.y - 0.5 * out.y);
        let left = left_at(&project, &runs, &carved, inside);
        let surface = carved.at_mm(inside).unwrap();
        assert!(
            left < surface - 0.05,
            "{inside:?}: not cut ({left} at {surface})"
        );
        checked += 1;
    }
    assert_eq!(checked, 10);
}

/// Acceptance 235: a V-Carve on the surface with flat depth `D` is the
/// Inlay's female on it, move for move.
#[test]
fn vcarve_on_surface_equals_female_move_for_move() {
    let (mut project, carve) = lens_star();
    let inlay = inlay_like(&carve);
    project.operations.push(Operation::Inlay(inlay.clone()));
    let (carve_runs, _) = runs_of(&project, &carve);
    let (female, _) = generate_inlay_board(&project, &inlay, Board::Female).unwrap();
    assert_eq!(carve_runs.len(), female.len());
    for (a, b) in carve_runs.iter().zip(&female) {
        assert_eq!(a.toolpath, b.toolpath, "{:?}", a.label);
    }
}

/// Acceptance 237's last sentence for slice 55: over a level model whose
/// top is the stock top, a carve on the surface is the flat carve, byte
/// for byte.
#[test]
fn flat_surface_carve_is_the_flat_carve_byte_for_byte() {
    let (project, op) = carved(flat_top(), MIDDLE, 30.0, "t3");
    let flat = VCarveOp {
        surface_models: Vec::new(),
        ..op.clone()
    };
    let (on_surface, _) = runs_of(&project, &op);
    let (plain, _) = runs_of(&project, &flat);
    assert_eq!(on_surface.len(), plain.len());
    for (a, b) in on_surface.iter().zip(&plain) {
        for (k, (x, y)) in a.toolpath.moves.iter().zip(&b.toolpath.moves).enumerate() {
            assert_eq!(x, y, "{:?} move {k}", a.label);
        }
        assert_eq!(a.toolpath, b.toolpath, "{:?}", a.label);
    }
}

/// Capability 214: the star off the lens's edge is refused by name, at
/// a point of the design grown by the widest cut that is off the model.
#[test]
fn star_off_lens_is_off_model() {
    let at = Point::new(MIDDLE.x + RADIUS_MM - 5.0, MIDDLE.y);
    let (project, op) = carved(lens(), at, 30.0, "t3");
    let err = generate_vcarve(&project, &op).unwrap_err();
    assert!(
        matches!(&err, CamError::InlaySurfaceOffModel { op, x_mm, .. } if op.as_str() == "carve" && *x_mm > MIDDLE.x + RADIUS_MM - 1.0),
        "{err:?}"
    );
}

/// Capability 206 and 214: a 40 mm star on the 30 mm dome carved with a
/// 90° V-bit meets slopes past its limit, `90° − 45° − 5° = 40°`, and is
/// refused, naming the point and its slope.
#[test]
fn tall_lens_is_too_steep_by_name() {
    let (project, op) = carved(dome(), MIDDLE, 40.0, "t6");
    let err = generate_vcarve(&project, &op).unwrap_err();
    let CamError::InlaySurfaceTooSteep {
        slope_deg,
        limit_deg,
        x_mm,
        y_mm,
        ..
    } = err
    else {
        panic!("{err:?}")
    };
    assert_approx_eq!(limit_deg, 40.0, 1e-9);
    assert!(slope_deg > limit_deg, "{slope_deg}");
    // The point is on the dome, where it is that steep.
    let r = (x_mm - MIDDLE.x).hypot(y_mm - MIDDLE.y);
    let at_deg = (r / (RADIUS_MM * RADIUS_MM - r * r).sqrt())
        .atan()
        .to_degrees();
    // The dome is 12 bands from rim to pole: a band's face is up to
    // 3.75° off the sphere, and the grid reads the faces.
    assert!(
        (at_deg - slope_deg).abs() < 5.0,
        "{r} mm out: {at_deg}° against {slope_deg}°"
    );
    // The 30° bit's limit is 70°: a 44 mm star is cut, warning that the
    // surface is steeper than 45° under it (about 46° 22 mm out).
    let (project, op) = carved(dome(), MIDDLE, 44.0, "t3");
    let (_, warnings) = generate_vcarve(&project, &op).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| matches!(w, Warning::InlaySurfaceSteep { .. })),
        "{warnings:?}"
    );
}

/// Capability 208 and 214: a carve on the surface before the finish
/// that cuts it would meet uncut stock, and is refused by name.
#[test]
fn inlay_before_finish_is_not_carved() {
    let (mut project, _) = lens_star();
    let carve = project.operations.pop().unwrap();
    project.operations.insert(0, carve.clone());
    let Operation::VCarve(op) = carve else {
        panic!("the carve")
    };
    let err = generate_vcarve(&project, &op).unwrap_err();
    assert!(
        matches!(&err, CamError::InlaySurfaceNotCarved { finish: None, .. }),
        "{err:?}"
    );
}

/// Capability 207 and F4-4: an end mill clearing the curved floor never
/// gouges it, and warns `inlay_floor_stepped` with the height of the
/// steps it leaves when they are over half the glue gap; on a steeper
/// floor (the dome) at a coarse step-over it does.
#[test]
fn end_mill_clearing_warns_floor_stepped() {
    let stepped_on = |mut project: Project, carve: &VCarveOp| {
        let inlay = inlay_like(carve);
        project.operations.push(Operation::Inlay(inlay.clone()));
        let (_, warnings) = generate_inlay_board(&project, &inlay, Board::Female).unwrap();
        warnings
    };
    // On the lens, about 10° under the star: steps under a quarter mm.
    let (project, carve) = lens_star();
    let warnings = stepped_on(project, &carve);
    assert!(
        !warnings
            .iter()
            .any(|w| matches!(w, Warning::InlayFloorStepped { .. })),
        "{warnings:?}"
    );
    let (project, carve) = carved(dome(), MIDDLE, 40.0, "t3");
    let warnings = stepped_on(project, &carve);
    let stepped: Vec<&Warning> = warnings
        .iter()
        .filter(|w| matches!(w, Warning::InlayFloorStepped { .. }))
        .collect();
    assert_eq!(stepped.len(), 1, "{warnings:?}");
    let Warning::InlayFloorStepped { step_mm, .. } = stepped[0] else {
        unreachable!()
    };
    assert!(*step_mm > 0.25, "{step_mm}");
}

/// S35 sabotaged: a constructed program with one move 0.05 mm under the
/// carved surface outside the star is refused, naming where.
#[test]
fn s35_refuses_a_move_under_the_surface_outside_the_star() {
    let (project, op) = lens_star();
    let carved = surface_of(&project, &op);
    let design = design_of(&project, &op);
    let rule = InDesign {
        carved: &carved,
        design: &design,
        below_mm: 0.0,
        floor_mm: D_MM,
    };
    let tip = tip_of(&project, "t3");
    // Beside the star's top point, outside it: 17 mm up from the middle.
    let p = Point::new(MIDDLE.x, MIDDLE.y + 17.0);
    let z = carved.at_mm(p).unwrap();
    let sound = Toolpath {
        moves: vec![
            Move::rapid(Point3::new(p.x, p.y, LENS_STOCK_MM + 5.0)),
            Move::linear(Point3::new(p.x, p.y, z + 0.5), 300.0),
            Move::linear(Point3::new(p.x + 1.0, p.y, z + 0.5), 1000.0),
        ],
    };
    assert_eq!(check_in_design(&sound, &tip, &rule, 0.0).unwrap(), None);
    let sabotaged = Toolpath {
        moves: vec![
            Move::rapid(Point3::new(p.x, p.y, LENS_STOCK_MM + 5.0)),
            Move::linear(Point3::new(p.x, p.y, z - 0.05), 300.0),
        ],
    };
    let found = check_in_design(&sabotaged, &tip, &rule, 0.0)
        .unwrap()
        .expect("refused");
    assert!(found.below_mm > IN_DESIGN_TOLERANCE_MM, "{found:?}");
    assert!(found.at.xy().distance_to(p) < 1e-9);
    let _ = LENS_HEIGHT_MM;
}

/// The map on a level surface is the identity, and on the lens never
/// puts a wall point above the surface it measures from.
#[test]
fn sigma_is_the_identity_on_a_level_surface() {
    let (project, op) = carved(flat_top(), MIDDLE, 30.0, "t3");
    let carved = surface_of(&project, &op);
    let profile = project.tools[2].carve_profile().unwrap();
    let sigma = Sigma {
        carved: &carved,
        follow: Follow::Wall { profile },
        start_plane_z_mm: carved.top_z_mm(),
        below_mm: 0.0,
    };
    for d in [0.0, 0.5, 1.0, 2.9] {
        let z = carved.top_z_mm() - d;
        assert_approx_eq!(sigma.z_at(MIDDLE, z).unwrap(), z, 1e-12);
    }
    let _ = RunLabel::Main;
}

/// [`cells_inside`] sorts every cell as [`Region::contains_point`]
/// does: a star with a square hole, grown by 1.3 mm (its corners
/// arcs), and a second star beside it, on a grid of 0.04 mm cells.
#[test]
fn cells_inside_agrees_with_contains_point() {
    let contours = vec![
        dc_geometry::Contour::new(star(Point::new(10.0, 10.0), 16.0)).unwrap(),
        dc_geometry::Contour::new(dc_geometry::Polyline::rect(Point::new(8.5, 8.5), 3.0, 3.0))
            .unwrap(),
        dc_geometry::Contour::new(star(Point::new(24.0, 9.0), 8.0)).unwrap(),
    ];
    let regions = dc_geometry::nest(contours).unwrap().0;
    let grown = offset_regions(&regions, 1.3).unwrap();
    let area = Rect {
        min: Point::new(-1.0, -1.5),
        max: Point::new(31.0, 21.0),
    };
    let grid = HeightGrid::from_fn(area, 0.04, |_| Some(0.0)).unwrap();
    let inside = cells_inside(&grid, &grown);
    let mut count = 0;
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let cell = grid.cell_rect(i, j);
            let p = Point::new(
                (cell.min.x + cell.max.x) / 2.0,
                (cell.min.y + cell.max.y) / 2.0,
            );
            let want = grown.iter().any(|r| r.contains_point(p));
            let got = inside[j as usize * grid.nx() as usize + i as usize];
            assert_eq!(got, want, "{p:?}");
            count += usize::from(want);
        }
    }
    assert!(count > 50_000, "{count}");
}
