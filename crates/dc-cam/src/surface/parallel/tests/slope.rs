// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceSlope.test.ts (the parallel cases)
//   src/engine/toolpaths/finishSurfaceSlopeGuitar.test.ts
//   src/engine/toolpaths/finishSurfaceSlopeParity.test.ts (what it is
//   for: no slope range, no change)

//! A Parallel finish with a slope range
//! (`docs/specs/phase-7/design.md`, "Test plan → The other strategies
//! (slices 15–18)"; functional spec, capability 144 and acceptance
//! 182). Each test that is a port names the upstream test it is of.
//! The domain's own tests are in `surface/slope/tests.rs`.
//!
//! The range only ever takes passes away: every test of what a finish
//! must never do (S23 to S26) is run here again with a range set.
//!
//! Nothing was re-derived for Y-up but what the Parallel tests already
//! were: a slope has no sign.
//!
//! Upstream cases not ported, and why:
//! - the waterline and constant scallop rows of "cuts and links stay on
//!   shallow bands": slices 16 and 17.
//! - "unit conversion preserves the selected slope band": upstream's
//!   project units.
//! - `finishSurfaceSlopeGuitar.test.ts`'s guitar: 315 000 triangles made
//!   by a script. Its idea is kept, on an exact dome: the cutter's
//!   location is worked out again from the shape's closed form, with
//!   none of the generator's code, its slope taken by centred
//!   differences, and no cutting point is where that is too steep.
//! - `finishSurfaceSlopeParity.test.ts`'s hashes are of PureCutCNC's
//!   own programs, which DreamCarve does not make. What it holds, that
//!   an operation with no slope range is cut as it was before there
//!   was one, is `a_finish_with_no_range_is_cut_as_it_was`.

use super::*;
use crate::surface::{SlopeDomain, asked_cell_mm};
use dc_geometry::Digest;
use std::collections::{BTreeMap, HashMap};

// ── Fixtures ────────────────────────────────────────────────────────

/// `op` cutting only from `min` to `max` degrees.
fn sloped(op: SurfaceFinishOp, min: Option<f64>, max: Option<f64>) -> SurfaceFinishOp {
    SurfaceFinishOp {
        slope_min_deg: min,
        slope_max_deg: max,
        ..op
    }
}

/// The cell `op`'s surface is sampled at, mm, and so the cell its slope
/// is measured over: the generator's own rule, from the operation.
fn cell_of(project: &Project, op: &SurfaceFinishOp) -> f64 {
    let tool = project.tools.iter().find(|t| t.id == op.tool).unwrap();
    let spacing_mm = op.step_over_fraction.unwrap() * tool.diameter_mm;
    let asked_mm = asked_cell_mm(tool.diameter_mm / 2.0, spacing_mm);
    let surface = Surface::of_finish(project, op).unwrap();
    crate::surface::limited_cell_mm(surface.area(), asked_mm)
}

/// The slope domain of `op`, as the safety pass asks for it.
fn domain_of(project: &Project, op: &SurfaceFinishOp) -> SlopeDomain {
    let tool = project.tools.iter().find(|t| t.id == op.tool).unwrap();
    let spacing_mm = op.step_over_fraction.unwrap() * tool.diameter_mm;
    Surface::of_finish(project, op)
        .unwrap()
        .slope_domain(op, asked_cell_mm(tool.diameter_mm / 2.0, spacing_mm))
        .unwrap()
        .expect("the operation sets a slope range")
}

/// Every cutting move of `toolpath`, links that stay down and plunges
/// among them, as points `step_mm` apart or less in plan, with both
/// ends.
fn sampled(toolpath: &Toolpath, step_mm: f64) -> Vec<Point3> {
    let mut out = Vec::new();
    for (a, b, _) in cuts(toolpath) {
        let steps = (a.xy().distance_to(b.xy()) / step_mm).ceil().max(1.0) as u32;
        for k in 0..=steps {
            let t = f64::from(k) / f64::from(steps);
            out.push(Point3::new(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
                a.z + (b.z - a.z) * t,
            ));
        }
    }
    out
}

/// A surface given as heights over a rectangle from the origin, as a
/// mesh of two triangles a `cell_mm` square: upstream's `slopeTestMesh`
/// without its skirt, which a Parallel finish does not need.
fn sheet(
    surface_mm: &dyn Fn(f64, f64) -> f64,
    width_mm: f64,
    depth_mm: f64,
    cell_mm: f64,
) -> TriMesh {
    let (nx, ny) = (
        (width_mm / cell_mm).round() as u32,
        (depth_mm / cell_mm).round() as u32,
    );
    let mut positions = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (f64::from(i) * cell_mm, f64::from(j) * cell_mm);
            positions.push(Point3::new(x, y, surface_mm(x, y)));
        }
    }
    let at = |i: u32, j: u32| j * (nx + 1) + i;
    let mut triangles = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            triangles.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            triangles.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    TriMesh::new(positions, triangles).unwrap()
}

/// `mesh`, `width_mm` by `depth_mm` in plan, as instance `s` at
/// (`x`, `y`) with its lowest point 5 mm above the stock's bottom, on a
/// 100 × 80 × 40 mm stock, and a rectangle `field` over the whole of
/// it to cut within: the cutter's centre stays its radius inside the
/// model's edges, so nothing is cut but the surface given.
fn sheet_project(mesh: &TriMesh, width_mm: f64, depth_mm: f64, (x, y): (f64, f64)) -> Project {
    let mut project = bare_project(100.0, 80.0, 40.0);
    project.models.push(mesh_model("m1", mesh));
    place(
        &mut project,
        "s",
        Some("m1"),
        vec![rect(width_mm, depth_mm)],
        Transform::translate(x, y),
        Some((5.0, 5.0 + mesh.bounds().height_mm())),
    );
    add_rect(&mut project, "field", x, y, width_mm, depth_mm);
    project
}

/// Where the mixed-slope sheet stands: its X = 0 is the project's 20.
const MIXED_X: f64 = 20.0;

/// Upstream's `mixedSlopeHeight`, from its lowest point: two shoulders
/// 10° steep with a 45° slope between them, from X = 20 to 40. As
/// instance `s`, 60 × 24 mm, at (20, 28).
fn mixed_slopes() -> Project {
    let shoulder = 10.0_f64.to_radians().tan();
    let height = |x: f64, _: f64| {
        x.min(20.0) * shoulder + (x - 20.0).clamp(0.0, 20.0) + (x - 40.0).max(0.0) * shoulder
    };
    sheet_project(
        &sheet(&height, 60.0, 24.0, 1.0),
        60.0,
        24.0,
        (MIXED_X, 28.0),
    )
}

/// The finish of the mixed slopes: the 3.175 mm ball, its passes half
/// its diameter apart along X, within `field`.
fn mixed_finish() -> SurfaceFinishOp {
    SurfaceFinishOp {
        boundary: inside(&["field"], &[]),
        direction: FinishDirection::BothWays,
        ..finish("s", "t2", 0.5)
    }
}

/// A toolpath's moves as one number: every move's kind, its end to a
/// millionth of a millimetre and its feed to a millionth of a
/// millimetre a minute. Not bit for bit: the last bit of a `hypot` is
/// the platform's.
fn digest(toolpath: &Toolpath) -> u64 {
    let millionths = |value: f64| (value * 1e6).round() as i64 as u64;
    let mut digest = Digest::new();
    for mv in &toolpath.moves {
        digest.u64(u64::from(mv.is_rapid()) + 2 * u64::from(mv.is_cut()));
        for value in [mv.to.x, mv.to.y, mv.to.z, mv.feed_mm_min.unwrap_or(-1.0)] {
            digest.u64(millionths(value));
        }
    }
    digest.u64(toolpath.moves.len() as u64);
    digest.finish()
}

/// Finishes made with no trigonometry, whose moves are the same on
/// every platform: by name, the project and the operation.
fn plain_finishes() -> Vec<(&'static str, Project, SurfaceFinishOp)> {
    let mut kept = flat_top();
    add_rect(&mut kept, "keep", 30.0, 36.0, 4.0, 5.0);
    vec![
        (
            "the wedge with the end mill along Y, leaving 0.3 mm",
            wedge_at_20_30(),
            SurfaceFinishOp {
                leave_mm: 0.3,
                angle_deg: 90.0,
                direction: FinishDirection::Climb,
                ..finish("w", "t1", 0.4)
            },
        ),
        (
            "a flat top round a kept shape with the ball",
            kept,
            SurfaceFinishOp {
                boundary: inside(&["top"], &["keep"]),
                direction: FinishDirection::BothWays,
                ..finish("b", "t2", 0.5)
            },
        ),
        (
            "the stepped sheet with the ball",
            stepped(),
            SurfaceFinishOp {
                boundary: inside(&["field"], &[]),
                direction: FinishDirection::BothWays,
                ..finish("s", "t2", 0.8)
            },
        ),
    ]
}

/// [`plain_finishes`], and three on shapes with every slope: the dome
/// at 30° across the grid, the cone and the mixed slopes.
fn finishes() -> Vec<(&'static str, Project, SurfaceFinishOp)> {
    let shapes = three_shapes();
    let mut all = plain_finishes();
    all.push((
        "the dome with the ball at 30°",
        shapes[0].project.clone(),
        SurfaceFinishOp {
            angle_deg: 30.0,
            ..finish("s", "t2", 0.5)
        },
    ));
    all.push((
        "the cone with the tapered ball nose",
        shapes[1].project.clone(),
        finish("s", "t4", 0.25),
    ));
    all.push(("the mixed slopes", mixed_slopes(), mixed_finish()));
    all
}

// ── No range, no change ─────────────────────────────────────────────

/// What `finishSurfaceSlopeParity.test.ts` holds: an operation that
/// sets no slope range is cut exactly as it was before there was one.
/// The numbers were taken from the generator as slice 11's accuracy
/// work left it, before the slope range was built: how many moves, and
/// [`digest`] of them.
#[test]
fn a_finish_with_no_range_is_cut_as_it_was() {
    let expected: [(usize, u64); 3] = [
        (1275, 0x1810_77ef_ba00_6d5d),
        (36, 0x0ee0_f1ae_70e0_a3ae),
        (35, 0xd5b0_2df3_d1e7_f0e7),
    ];
    let mut found = Vec::new();
    for (name, project, op) in plain_finishes() {
        let (toolpath, _) = cut(&project, &op);
        eprintln!(
            "pin: {name}: ({}, 0x{:016x}),",
            toolpath.moves.len(),
            digest(&toolpath)
        );
        found.push((toolpath.moves.len(), digest(&toolpath)));
    }
    assert_eq!(found, expected);
}

/// A range of everything, 0° to 90°, takes nothing away: the moves and
/// the warnings are those of no range at all.
#[test]
fn the_whole_range_cuts_what_no_range_cuts() {
    for (name, project, op) in finishes() {
        let plain = cut(&project, &op);
        for (min, max) in [
            (Some(0.0), Some(90.0)),
            (Some(0.0), None),
            (None, Some(90.0)),
        ] {
            let whole = cut(&project, &sloped(op.clone(), min, max));
            assert_eq!(whole, plain, "{name}: {min:?} to {max:?}");
        }
    }
}

// ── The bands ───────────────────────────────────────────────────────

/// Port of "parallel: cuts and links stay on shallow bands; crossings
/// travel at safe Z". On two 10° shoulders with a 45° slope between
/// them, 0° to 30° cuts both shoulders and nothing of the slope, 30° to
/// 90° the slope and nothing of the shoulders, and the tool crosses
/// from one shoulder to the other only at safe Z.
///
/// The filter follows the cutter's location, not the model's kinks:
/// with a ball of radius R the slope begins where the ball touches both
/// faces of the lower kink, `R·sin(27.5°)/cos(17.5°)` before it, and
/// the ball rolling over the upper kink comes down to 30° `R·sin(30°)`
/// before that one. Each edge is held within a cell and a half: the
/// mask's own step, and the half a cell's diagonal that a cell holding
/// its highest puts the surface uphill.
#[test]
fn a_range_selects_its_bands() {
    let project = mixed_slopes();
    let op = mixed_finish();
    let cell_mm = cell_of(&project, &op);
    let allowed_mm = 1.5 * cell_mm;
    let begins = MIXED_X + 20.0 - BALL * 27.5_f64.to_radians().sin() / 17.5_f64.to_radians().cos();
    let ends = MIXED_X + 40.0 - BALL * 30.0_f64.to_radians().sin();

    let (shallow, warnings) = cut(&project, &sloped(op.clone(), Some(0.0), Some(30.0)));
    assert!(warnings.is_empty(), "{warnings:?}");
    let points = sampled(&shallow, cell_mm / 2.0);
    let left = points
        .iter()
        .filter(|p| p.x < MIXED_X + 30.0)
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max);
    let right = points
        .iter()
        .filter(|p| p.x > MIXED_X + 30.0)
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    eprintln!(
        "bands: cell {cell_mm:.4} mm; the left shoulder is cut to {:+.3} cells of where the slope begins, the right from {:+.3} cells of where it ends",
        (left - begins) / cell_mm,
        (right - ends) / cell_mm
    );
    assert!(
        points.iter().any(|p| p.x < MIXED_X + 15.0),
        "the left shoulder"
    );
    assert!(
        points.iter().any(|p| p.x > MIXED_X + 45.0),
        "the right shoulder"
    );
    assert!(
        (left - begins).abs() <= allowed_mm,
        "{left} against {begins}"
    );
    assert!((right - ends).abs() <= allowed_mm, "{right} against {ends}");
    // The two pieces are joined at safe Z and no lower.
    let safe_z_mm = 40.0 + op.safe_z_mm;
    let mut crossings = 0;
    for w in shallow.moves.windows(2) {
        let (a, b) = (w[0].to, w[1].to);
        if a.x.min(b.x) < MIXED_X + 23.0 && a.x.max(b.x) > MIXED_X + 38.0 {
            crossings += 1;
            assert!(w[1].is_rapid(), "{a:?} to {b:?}");
            assert_approx_eq!(a.z, safe_z_mm, 1e-9);
            assert_approx_eq!(b.z, safe_z_mm, 1e-9);
        }
    }
    assert!(crossings > 0, "both pieces need a crossing");

    // The other half: the slope, and nothing of the shoulders.
    let (steep, warnings) = cut(&project, &sloped(op.clone(), Some(30.0), None));
    assert!(warnings.is_empty(), "{warnings:?}");
    let points = sampled(&steep, cell_mm / 2.0);
    let (from, to) = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |m, p| {
            (m.0.min(p.x), m.1.max(p.x))
        });
    assert!(
        (from - begins).abs() <= allowed_mm,
        "{from} against {begins}"
    );
    assert!((to - ends).abs() <= allowed_mm, "{to} against {ends}");
    assert!(points.iter().any(|p| (p.x - MIXED_X - 30.0).abs() < 1.0));

    // One end alone: at most 30° is the same cut as 0° to 30°.
    let (one_ended, _) = cut(&project, &sloped(op, None, Some(30.0)));
    assert_eq!(one_ended, shallow);
}

/// Acceptance 182 and upstream's "the empty range": a range no surface
/// is in cuts nothing and says so, with the range as it was read; so
/// does one whose surface is all outside what the boundary lets the
/// cutter reach.
#[test]
fn an_empty_range_warns_and_cuts_nothing() {
    let project = mixed_slopes();
    for (min, max, said) in [
        (None, Some(5.0), (0.0, 5.0)),
        (Some(89.0), Some(90.0), (89.0, 90.0)),
        (Some(60.0), None, (60.0, 90.0)),
    ] {
        let (toolpath, warnings) = cut(&project, &sloped(mixed_finish(), min, max));
        assert!(toolpath.moves.is_empty(), "{min:?} to {max:?}");
        assert_eq!(
            warnings,
            [Warning::SurfaceSlopeEmpty {
                op: OperationId::new("o3"),
                slope_min_deg: said.0,
                slope_max_deg: said.1,
            }],
            "{min:?} to {max:?}"
        );
    }
    // Held to the middle of the slope: the shoulders' 10° is on the
    // grid, under the cutter's edge, and nowhere its centre may be.
    let mut project = mixed_slopes();
    add_rect(&mut project, "middle", MIXED_X + 18.2, 28.0, 17.8, 24.0);
    let op = SurfaceFinishOp {
        boundary: inside(&["middle"], &[]),
        ..mixed_finish()
    };
    assert!(!cut(&project, &op).0.moves.is_empty());
    let shallow = sloped(op, None, Some(30.0));
    assert!(
        !domain_of(&project, &shallow).is_empty(),
        "10° is on the grid"
    );
    let (toolpath, warnings) = cut(&project, &shallow);
    assert!(toolpath.moves.is_empty());
    assert_eq!(
        warnings.iter().map(Warning::code).collect::<Vec<_>>(),
        [WarningCode::SurfaceSlopeEmpty]
    );
}

/// Acceptance 182 and the invalid half of upstream's "bounds are
/// opt-in": a range that is upside down, or has an end outside 0° to
/// 90° or that is not a number, is the error and cuts nothing. It is
/// never read as no range.
#[test]
fn an_upside_down_range_is_the_error() {
    let project = mixed_slopes();
    for (min, max) in [
        (Some(60.0), Some(30.0)),
        (Some(-1.0), None),
        (None, Some(91.0)),
        (Some(f64::NAN), None),
        (None, Some(f64::INFINITY)),
    ] {
        let refused = generate(&project, &sloped(mixed_finish(), min, max)).unwrap_err();
        assert!(
            matches!(refused, CamError::SurfaceSlopeInvalid { .. }),
            "{min:?} to {max:?}: {refused:?}"
        );
    }
    assert_eq!(
        generate(&project, &sloped(mixed_finish(), Some(60.0), Some(30.0)))
            .unwrap_err()
            .to_string(),
        "operation `o3` has slope_min_deg 60° and slope_max_deg 30°; a slope is from 0 (flat) to 90 degrees (vertical), the least no greater than the greatest"
    );
}

// ── Against the shape itself ────────────────────────────────────────

/// Where a ball of `radius_mm` must have its tip over `p` to touch
/// `ground_mm` and no more, mm: the highest of the ground under it less
/// the ball's own underside, looked for over the ball's whole footprint
/// and then closely round the best place found. From the ground's
/// closed form and a sphere's, with nothing of the generator's.
fn ball_location_mm(ground_mm: &dyn Fn(Point) -> f64, radius_mm: f64, p: Point) -> f64 {
    let lifted = |q: Point| {
        let d_mm = q.distance_to(p);
        if d_mm >= radius_mm {
            return f64::NEG_INFINITY;
        }
        ground_mm(q) - (radius_mm - (radius_mm * radius_mm - d_mm * d_mm).sqrt())
    };
    let mut best = (p, lifted(p));
    for ring in 1..=12 {
        let d_mm = radius_mm * (f64::from(ring) - 0.5) / 12.0;
        for spoke in 0..36 {
            let a = f64::from(spoke) * std::f64::consts::TAU / 36.0;
            let q = Point::new(p.x + d_mm * a.cos(), p.y + d_mm * a.sin());
            let z = lifted(q);
            if z > best.1 {
                best = (q, z);
            }
        }
    }
    let mut step_mm = radius_mm / 24.0;
    for _ in 0..6 {
        let centre = best.0;
        for a in -2..=2 {
            for b in -2..=2 {
                let q = Point::new(
                    centre.x + f64::from(a) * step_mm,
                    centre.y + f64::from(b) * step_mm,
                );
                let z = lifted(q);
                if z > best.1 {
                    best = (q, z);
                }
            }
        }
        step_mm /= 3.0;
    }
    best.1
}

/// The slope of a ball's location over a ground, on a lattice of its
/// own: `pitch_mm` from the project's origin, not the generator's grid.
struct Oracle<'g> {
    ground_mm: &'g dyn Fn(Point) -> f64,
    radius_mm: f64,
    pitch_mm: f64,
    heights: HashMap<(i64, i64), f64>,
}

impl Oracle<'_> {
    fn height(&mut self, node: (i64, i64)) -> f64 {
        if let Some(&z) = self.heights.get(&node) {
            return z;
        }
        let p = Point::new(node.0 as f64 * self.pitch_mm, node.1 as f64 * self.pitch_mm);
        let z = ball_location_mm(self.ground_mm, self.radius_mm, p);
        self.heights.insert(node, z);
        z
    }

    /// The slope at `node`, degrees: centred differences, a pitch each
    /// way.
    fn slope_deg(&mut self, (i, j): (i64, i64)) -> f64 {
        let dx = (self.height((i + 1, j)) - self.height((i - 1, j))) / (2.0 * self.pitch_mm);
        let dy = (self.height((i, j + 1)) - self.height((i, j - 1))) / (2.0 * self.pitch_mm);
        dx.hypot(dy).atan().to_degrees()
    }

    /// Whether any node within `reach` nodes of the one `p` is over is
    /// at most `most_deg` steep.
    fn is_gentle_near(&mut self, p: Point, most_deg: f64, reach: i64) -> bool {
        let (i, j) = (
            (p.x / self.pitch_mm).floor() as i64,
            (p.y / self.pitch_mm).floor() as i64,
        );
        for b in -reach..=reach {
            for a in -reach..=reach {
                if self.slope_deg((i + a, j + b)) <= most_deg + 1e-6 {
                    return true;
                }
            }
        }
        false
    }
}

/// How many of the oracle's nodes round a cutting point may be looked
/// at for one that is in the range: upstream's 3 × 3 cells is one node
/// each way, for the mask's own step of a cell, on an oracle that reads
/// the generator's own height map; one more here, for an oracle on a
/// lattice of its own, which is up to a cell from the generator's, and
/// for the generator's grid holding each cell's highest.
const ORACLE_REACH: i64 = 2;

/// The idea of `finishSurfaceSlopeGuitar.test.ts`, on the dome: with 0°
/// to 30° no cutting point, link or plunge, sampled every half cell
/// along every move, is where the ball's location is steeper than 30°
/// by an oracle that shares nothing with the generator, within
/// [`ORACLE_REACH`] of its nodes; and without the range there are such
/// points, so the dome does hold what the range leaves out.
#[test]
fn nothing_is_cut_where_the_cutters_location_is_too_steep() {
    let stood = stood(
        shapes::hemisphere(12.0, 48, 24),
        Point::new(50.0, 40.0),
        5.0,
        24.0,
    );
    let op = finish("s", "t2", 0.5);
    let cell_mm = cell_of(&stood.project, &op);
    let ground = |q: Point| stood.top_mm(q).map_or(5.0, |z| z.max(5.0));
    let mut oracle = Oracle {
        ground_mm: &ground,
        radius_mm: BALL,
        pitch_mm: cell_mm,
        heights: HashMap::new(),
    };
    // The oracle agrees with a sphere: at the 30° circle of the ball's
    // location, R + r from the dome's axis times sin 30°, it reads 30°
    // within the dome's own flat faces.
    let on_circle = Point::new(50.0 + (12.0 + BALL) * 0.5, 40.0);
    let node = (
        (on_circle.x / cell_mm).round() as i64,
        (on_circle.y / cell_mm).round() as i64,
    );
    let read = oracle.slope_deg(node);
    assert!((read - 30.0).abs() < 4.0, "the oracle reads {read}° at 30°");

    let (whole, _) = cut(&stood.project, &op);
    let rejected = sampled(&whole, cell_mm / 2.0)
        .iter()
        .step_by(7)
        .filter(|p| !oracle.is_gentle_near(p.xy(), 30.0, ORACLE_REACH))
        .count();
    assert!(
        rejected > 100,
        "the dome must have steep surface: {rejected}"
    );

    let (shallow, warnings) = cut(&stood.project, &sloped(op, Some(0.0), Some(30.0)));
    assert!(warnings.is_empty(), "{warnings:?}");
    let points = sampled(&shallow, cell_mm / 2.0);
    assert!(points.len() > 1000, "{}", points.len());
    let mut steep = 0;
    let mut tight = 0;
    for p in &points {
        if !oracle.is_gentle_near(p.xy(), 30.0, ORACLE_REACH) {
            steep += 1;
        }
        if !oracle.is_gentle_near(p.xy(), 30.0, 1) {
            tight += 1;
        }
    }
    eprintln!(
        "oracle: cell {cell_mm:.4} mm; of {} cutting points {steep} are steeper than 30° within {ORACLE_REACH} nodes, {tight} within one; {} nodes read",
        points.len(),
        oracle.heights.len()
    );
    assert_eq!(steep, 0);
    // The cap is cut, and out to near its 30° circle.
    let reach = points
        .iter()
        .map(|p| p.xy().distance_to(Point::new(50.0, 40.0)))
        .fold(0.0, f64::max);
    let circle = (12.0 + BALL) * 0.5;
    assert!(
        (reach - circle).abs() <= 3.0 * cell_mm,
        "cut out to {reach} mm; the 30° circle is at {circle}"
    );
}

/// The stretches of each pass of `toolpath`, by the pass's `v` in
/// millionths of a millimetre: where it cuts along the pass, as (from,
/// to) in `u`, sorted, the ones that touch made one. Passes along X.
fn stretches(toolpath: &Toolpath) -> BTreeMap<i64, Vec<(f64, f64)>> {
    let mut by_pass: BTreeMap<i64, Vec<(f64, f64)>> = BTreeMap::new();
    for (a, b, v) in along(toolpath, 0.0) {
        by_pass
            .entry((v * 1e6).round() as i64)
            .or_default()
            .push((a.x.min(b.x), a.x.max(b.x)));
    }
    for spans in by_pass.values_mut() {
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for &(from, to) in spans.iter() {
            match joined.last_mut() {
                Some(last) if from <= last.1 + 1e-9 => last.1 = last.1.max(to),
                _ => joined.push((from, to)),
            }
        }
        *spans = joined;
    }
    by_pass
}

/// How much of `a` is also in `b`, mm: both sorted, neither overlapping
/// itself.
fn shared_mm(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    a.iter()
        .flat_map(|x| {
            b.iter()
                .map(move |y| (x.1.min(y.1) - x.0.max(y.0)).max(0.0))
        })
        .sum()
}

fn length_mm(spans: &[(f64, f64)]) -> f64 {
    spans.iter().map(|s| s.1 - s.0).sum()
}

/// Acceptance 182. On the hemisphere, 0° to 45° and 45° to 90° cut
/// complementary parts: on every pass, what the two cut together is
/// what the finish with no range cuts, with no gap between them and no
/// overlap; and where they meet is the 45° circle of the cutter's
/// location, `(r + R)·sin 45°` from the dome's axis, where the ball
/// touches the dome's own 45° circle, within a cell and a half of the
/// grid the slope is measured on: the mask's own step along a pass that
/// crosses it aslant, and the half a cell's diagonal that a cell
/// holding its highest puts the surface uphill. Measured: from 0.59 of
/// a cell inside the circle to 1.13 outside it, 0.12 and 0.22 mm.
///
/// The dome is cut inside a circle that keeps the ball on it, so there
/// is one meeting and no floor.
#[test]
fn slope_halves_meet_at_forty_five() {
    let centre = Point::new(50.0, 40.0);
    let mut stood = stood(shapes::hemisphere(12.0, 96, 48), centre, 5.0, 24.0);
    place(
        &mut stood.project,
        "ring",
        None,
        vec![Polyline::circle(Point::new(0.0, 0.0), 13.2)],
        Transform::translate(centre.x, centre.y),
        None,
    );
    let op = SurfaceFinishOp {
        boundary: inside(&["ring"], &[]),
        direction: FinishDirection::BothWays,
        ..finish("s", "t2", 0.25)
    };
    let cell_mm = cell_of(&stood.project, &op);
    let circle_mm = (12.0 + BALL) * std::f64::consts::FRAC_1_SQRT_2;
    let (whole, _) = cut(&stood.project, &op);
    let (low, low_warnings) = cut(&stood.project, &sloped(op.clone(), Some(0.0), Some(45.0)));
    let (high, high_warnings) = cut(&stood.project, &sloped(op.clone(), Some(45.0), Some(90.0)));
    assert!(low_warnings.is_empty() && high_warnings.is_empty());

    let (whole, low, high) = (stretches(&whole), stretches(&low), stretches(&high));
    assert!(whole.len() > 25, "{} passes", whole.len());
    let none: Vec<(f64, f64)> = Vec::new();
    let (mut gap_mm, mut overlap_mm, mut beyond_mm) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut inmost, mut outmost) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut meetings = 0;
    for (v, all) in &whole {
        let (lows, highs) = (low.get(v).unwrap_or(&none), high.get(v).unwrap_or(&none));
        let covered = shared_mm(all, lows) + shared_mm(all, highs);
        overlap_mm = overlap_mm.max(shared_mm(lows, highs));
        gap_mm = gap_mm.max(length_mm(all) - covered + shared_mm(lows, highs));
        beyond_mm = beyond_mm.max(length_mm(lows) + length_mm(highs) - covered);
        // Where a half's stretch ends and the whole pass does not.
        let y = *v as f64 / 1e6;
        for &(from, to) in lows.iter().chain(highs) {
            for end in [from, to] {
                if all
                    .iter()
                    .any(|w| (w.0 - end).abs() < 1e-6 || (w.1 - end).abs() < 1e-6)
                {
                    continue;
                }
                let off = Point::new(end, y).distance_to(centre) - circle_mm;
                inmost = inmost.min(off);
                outmost = outmost.max(off);
                meetings += 1;
            }
        }
    }
    // A pass of either half is a pass of the whole.
    for v in low.keys().chain(high.keys()) {
        assert!(
            whole.contains_key(v),
            "a pass at {v} the whole does not have"
        );
    }
    eprintln!(
        "45°: cell {cell_mm:.4} mm; widest gap {gap_mm:.2e} mm, overlap {overlap_mm:.2e} mm, beyond the whole {beyond_mm:.2e} mm; {meetings} meetings from {:+.3} to {:+.3} cells off the 45° circle ({:+.4} to {:+.4} mm)",
        inmost / cell_mm,
        outmost / cell_mm,
        inmost,
        outmost
    );
    assert!(meetings > 50, "{meetings}");
    assert!(gap_mm <= 1e-6, "a gap of {gap_mm} mm");
    assert!(overlap_mm <= 1e-6, "an overlap of {overlap_mm} mm");
    assert!(beyond_mm <= 1e-6, "{beyond_mm} mm the whole does not cut");
    assert!(
        inmost >= -1.5 * cell_mm && outmost <= 1.5 * cell_mm,
        "the halves meet {inmost} to {outmost} mm off the 45° circle; the cell is {cell_mm}"
    );
    // Each half's passes are on its own side of the circle.
    for (half, toolpath, inside_it) in [("low", &low, true), ("high", &high, false)] {
        for spans in toolpath
            .iter()
            .flat_map(|(v, spans)| spans.iter().map(move |s| (*v as f64 / 1e6, *s)))
        {
            let (y, (from, to)) = spans;
            for x in [from, to, (from + to) / 2.0] {
                let off = Point::new(x, y).distance_to(centre) - circle_mm;
                assert!(
                    if inside_it {
                        off <= 1.5 * cell_mm
                    } else {
                        off >= -1.5 * cell_mm
                    },
                    "the {half} half cuts {off} mm off the 45° circle"
                );
            }
        }
    }
}

// ── Links ───────────────────────────────────────────────────────────

/// Where the stepped sheet stands: its Y = 0 is the project's 20.
const STEP_Y: f64 = 20.0;

/// A flat with a step down 0.25 mm in 0.25 mm across it, 45° steep, at
/// Y = 16 of a 40 × 40 mm sheet at (30, 20): low enough that a link
/// across it may stay down. The ball rolls over the step's edge from 16
/// to 16.86, steeper than 10° from 16.28 on: a strip 0.58 mm wide
/// about 16.57, between the passes at 15.56 and 18.10 that a stepover
/// of 0.8 gives.
fn stepped() -> Project {
    let height = |_: f64, y: f64| 0.25 - ((y - 16.0) / 0.25).clamp(0.0, 1.0) * 0.25;
    sheet_project(
        &sheet(&height, 40.0, 40.0, 0.25),
        40.0,
        40.0,
        (30.0, STEP_Y),
    )
}

/// Port of "links reject holes and gaps", through the generator: a
/// link that stays down never crosses what the range leaves out. Over a
/// step 0.25 mm high the finish with no range links one pass to the next
/// across the step, following it down; with 0° to 10° the strip where
/// the ball rolls over the step is left out, the passes either side of
/// it are still cut, and the tool goes from one to the other at safe Z.
/// Every point of every cutting move, link or pass, is in the slope
/// domain.
#[test]
fn no_link_crosses_what_the_range_leaves_out() {
    let project = stepped();
    let op = SurfaceFinishOp {
        boundary: inside(&["field"], &[]),
        direction: FinishDirection::BothWays,
        ..finish("s", "t2", 0.8)
    };
    let strip = STEP_Y + 16.57;
    let crossing = |toolpath: &Toolpath| {
        cuts(toolpath)
            .iter()
            .filter(|(a, b, _)| a.y.min(b.y) < strip && a.y.max(b.y) > strip)
            .count()
    };
    let (whole, _) = cut(&project, &op);
    assert!(
        crossing(&whole) > 0,
        "with no range a link stays down across the step"
    );
    assert_eq!(plunges(&whole, 40.0 + op.safe_z_mm), 1);

    let shallow = sloped(op, None, Some(10.0));
    let (toolpath, warnings) = cut(&project, &shallow);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(crossing(&toolpath), 0, "a cutting move crosses the strip");
    // Both sides are cut, the passes nearest the strip among them.
    let vs = pass_vs(&toolpath, 0.0);
    for y in [15.56, 18.10] {
        assert!(
            vs.iter().any(|v| (v - STEP_Y - y).abs() < 0.01),
            "the pass at {y} is cut: {vs:?}"
        );
    }
    assert!(!vs.iter().any(|v| (v - strip).abs() < 0.3), "{vs:?}");
    // It lifts once more than without the range: over the strip.
    assert_eq!(plunges(&toolpath, 40.0 + shallow.safe_z_mm), 2);
    // Every cutting move is in the slope domain all along it.
    let domain = domain_of(&project, &shallow);
    let mut links = 0;
    for (a, b, _) in cuts(&toolpath) {
        if (a.y - b.y).abs() > 1e-6 {
            links += 1;
            assert!(domain.link_inside(a.xy(), b.xy()), "{a:?} to {b:?}");
        }
    }
    assert!(
        links > 5,
        "the passes on each side are still linked: {links}"
    );
    for p in sampled(&toolpath, domain.cell_mm() / 4.0) {
        assert!(
            domain.holds(p.xy(), 1e-9),
            "{p:?} is outside the slope domain"
        );
    }
}

/// The same on the dome, at an angle, for each half of the range: every
/// point of every cutting move, links that stay down among them, is in
/// the operation's slope domain as the safety pass will ask for it, and
/// in the surface's own domain.
#[test]
fn every_cutting_point_is_in_the_slope_domain() {
    let shapes = three_shapes();
    for (min, max) in [(None, Some(40.0)), (Some(40.0), None)] {
        for (name, tool, step_over) in FOUR_TOOLS {
            let op = sloped(
                SurfaceFinishOp {
                    angle_deg: 30.0,
                    direction: FinishDirection::BothWays,
                    ..finish("s", tool, step_over)
                },
                min,
                max,
            );
            let project = &shapes[0].project;
            let (toolpath, _) = cut(project, &op);
            let domain = domain_of(project, &op);
            let points = sampled(&toolpath, domain.cell_mm() / 4.0);
            assert!(
                points.len() > 500,
                "{name} {min:?} to {max:?}: {}",
                points.len()
            );
            for p in points {
                assert!(
                    domain.holds(p.xy(), 1e-9),
                    "{name} {min:?} to {max:?}: {p:?} is outside the slope domain"
                );
            }
        }
    }
}

// ── S23 to S26 with a range set ─────────────────────────────────────

/// The two halves a range is tried at, on shapes whose slopes run from
/// flat to upright.
const HALVES: [(Option<f64>, Option<f64>); 2] = [(None, Some(35.0)), (Some(35.0), None)];

/// S24 and acceptance 178 with a slope range set: on the dome, the cone
/// and the wedge, with each of the four cutters, for each half of the
/// range, at 30° across the grid, no point of the cutter's true shape
/// is under the shape's closed form anywhere along any cutting move,
/// link or plunge (10⁻⁶ mm, as without a range), and wherever its axis
/// is over the shape the cutter is within 0.10 mm of it along the
/// surface's normal, and straight up where the surface climbs at 45° or
/// less. The range takes passes away and changes no height: the bounds
/// are `the_cutter_never_enters_an_exact_shape`'s own.
#[test]
fn the_cutter_never_enters_an_exact_shape_with_a_range_set() {
    let mut failed: Vec<String> = Vec::new();
    for stood in three_shapes() {
        for (name, tool, step_over) in FOUR_TOOLS {
            let mut cut_mm = 0.0;
            for (min, max) in HALVES {
                let op = sloped(
                    SurfaceFinishOp {
                        angle_deg: 30.0,
                        ..finish("s", tool, step_over)
                    },
                    min,
                    max,
                );
                let what = format!(
                    "{} with the {name} from {min:?} to {max:?}",
                    stood.shape.name()
                );
                let (toolpath, _) = cut(&stood.project, &op);
                let surface = Surface::of_finish(&stood.project, &op).unwrap();
                let tip = *surface.tip();
                let floor_mm = surface.floor_z_mm();
                let ground = |q: Point| stood.top_mm(q).map_or(floor_mm, |z| z.max(floor_mm));
                let found = swept(&toolpath, &tip, &ground);
                if found.deepest_mm > NEVER_UNDER_MM {
                    failed.push(format!(
                        "{what}: {:.7} mm into the shape at {:?}",
                        found.deepest_mm, found.at
                    ));
                }
                let (probes, profile) = (probes(&tip), profile_of(&tip));
                let mut last = Point::new(f64::INFINITY, f64::INFINITY);
                let (mut normal_mm, mut gentle_mm) = (0.0_f64, 0.0_f64);
                // How near, on the moves across the surface: a plunge
                // starts at safe Z, which is not near.
                let across = Toolpath {
                    moves: toolpath
                        .moves
                        .windows(2)
                        .filter(|w| w[1].is_cut() && w[0].to.xy().distance_to(w[1].to.xy()) > 1e-9)
                        .flat_map(|w| [Move::rapid(w[0].to), w[1]])
                        .collect(),
                };
                for at in positions(&across) {
                    if stood.top_mm(at.xy()).is_none() || at.xy().distance_to(last) < 0.1 {
                        continue;
                    }
                    last = at.xy();
                    let here = ride(&tip, &probes, &profile, at, &ground);
                    normal_mm = normal_mm.max(here.normal_mm);
                    if here.slope <= 1.0 {
                        gentle_mm = gentle_mm.max(here.up_mm);
                    }
                }
                if normal_mm > RIDE_MM || gentle_mm > RIDE_MM {
                    failed.push(format!(
                        "{what}: {normal_mm:.4} mm off the shape along the normal, {gentle_mm:.4} mm straight up over 45° or less"
                    ));
                }
                eprintln!(
                    "S24 sloped {what}: deepest {:.7}; off the shape {normal_mm:.4} along the normal, {gentle_mm:.4} straight up at 45° or less; {} moves",
                    found.deepest_mm,
                    toolpath.moves.len()
                );
                cut_mm += cuts(&toolpath)
                    .iter()
                    .map(|(a, b, _)| a.xy().distance_to(b.xy()))
                    .sum::<f64>();
            }
            // Between them the halves cut the shape: neither test
            // passes for want of moves.
            assert!(
                cut_mm > 100.0,
                "{} {name}: {cut_mm} mm cut",
                stood.shape.name()
            );
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// S23 with a range set: with the wedge inside, above and through the
/// stock, no cutting point of either half is below the stock's bottom
/// or the operation's floor, and no cut is above the stock's top.
#[test]
fn nothing_is_cut_below_the_floor_with_a_range_set() {
    for (name, (bottom, top), floor_mm) in [
        ("inside", (5.0, 15.0), 5.0),
        ("above", (12.0, 22.0), 12.0),
        ("through", (-4.0, 6.0), 0.0),
    ] {
        let mut project = wedge_at_20_30();
        project.instances[0].z_bottom_mm = Some(bottom);
        project.instances[0].z_top_mm = Some(top);
        for (_, tool, step_over) in FOUR_TOOLS {
            let mut cut_moves = 0;
            for (min, max) in [(None, Some(15.0)), (Some(15.0), None)] {
                let op = sloped(finish("w", tool, step_over), min, max);
                let (toolpath, _) = cut(&project, &op);
                let surface = Surface::of_finish(&project, &op).unwrap();
                assert_approx_eq!(surface.floor_z_mm(), floor_mm, 1e-12);
                for (a, b, _) in cuts(&toolpath) {
                    cut_moves += 1;
                    let low = a.z.min(b.z);
                    assert!(
                        low >= floor_mm - 1e-9 && low >= 0.0,
                        "{name} {tool} {min:?} to {max:?}: {a:?} {b:?}"
                    );
                    assert!(
                        b.z <= 20.0 + 1e-9 || a.z > 20.0,
                        "{name} {tool}: a cut above the stock top: {a:?} {b:?}"
                    );
                }
            }
            assert!(cut_moves > 10, "{name} {tool}: nothing cut");
        }
    }
}

/// S25 with a range set: round a shape to keep out of that stands on
/// the wedge's slope, inside a shape to cut within, no point of the
/// cutter's body is in the kept column or outside the field on any
/// cutting move, for each of the four cutters and each half of the
/// range.
#[test]
fn the_cutters_body_stays_out_of_a_kept_shape_with_a_range_set() {
    let mut project = wedge_at_20_30();
    add_rect(&mut project, "field", 14.0, 24.0, 44.0, 32.0);
    add_rect(&mut project, "keep", 30.0, 44.0, 8.0, 10.0);
    for (name, tool, step_over) in FOUR_TOOLS {
        let mut cut_moves = 0;
        for (min, max) in [(None, Some(15.0)), (Some(15.0), None)] {
            let op = sloped(
                SurfaceFinishOp {
                    boundary: inside(&["field"], &["keep"]),
                    direction: FinishDirection::BothWays,
                    ..finish("w", tool, step_over)
                },
                min,
                max,
            );
            let (toolpath, _) = cut(&project, &op);
            let surface = Surface::of_finish(&project, &op).unwrap();
            let radius_mm = surface.tip().radius_mm();
            cut_moves += cuts(&toolpath).len();
            for at in positions(&toolpath) {
                let dx = (30.0 - at.x).max(at.x - 38.0).max(0.0);
                let dy = (44.0 - at.y).max(at.y - 54.0).max(0.0);
                assert!(
                    dx.hypot(dy) >= radius_mm - 0.01,
                    "{name} {min:?} to {max:?}: the cutter's edge is in the column at {at:?}"
                );
                assert!(
                    at.x >= 14.0 + radius_mm - 0.01
                        && at.x <= 58.0 - radius_mm + 0.01
                        && at.y >= 24.0 + radius_mm - 0.01
                        && at.y <= 56.0 - radius_mm + 0.01,
                    "{name}: the cutter leaves the field at {at:?}"
                );
                assert!(surface.kept().clear_at(at), "{name}: {at:?}");
            }
        }
        assert!(cut_moves > 10, "{name}: nothing cut");
    }
}

/// S26 with a range set: every cutting move, link and plunge of each
/// half, on the three shapes with the four cutters, is fed
/// `descent_feed_mm_min` of its two ends, so none falls faster than the
/// plunge rate; the toolpath ends at safe Z.
#[test]
fn every_descent_is_fed_as_a_plunge_with_a_range_set() {
    let (feed, plunge) = (1000.0, 300.0);
    for stood in three_shapes() {
        for (name, tool, step_over) in FOUR_TOOLS {
            for (min, max) in HALVES {
                let (toolpath, _) = cut(
                    &stood.project,
                    &sloped(finish("s", tool, step_over), min, max),
                );
                for (a, b, fed) in cuts(&toolpath) {
                    assert_approx_eq!(fed, descent_feed_mm_min(a, b, feed, plunge), 1e-9);
                    let fall_mm = a.z - b.z;
                    if fall_mm > 0.0 {
                        let length_mm = a.xy().distance_to(b.xy()).hypot(fall_mm);
                        assert!(
                            fed * fall_mm / length_mm <= plunge * (1.0 + 1e-9),
                            "{name} {min:?} to {max:?}: {a:?} to {b:?} falls at {}",
                            fed * fall_mm / length_mm
                        );
                    } else {
                        assert_approx_eq!(fed, feed, 1e-9);
                    }
                }
                if let Some(last) = toolpath.moves.last() {
                    assert!(last.is_rapid());
                    assert_approx_eq!(last.to.z, 29.0, 1e-9);
                }
            }
        }
    }
}
