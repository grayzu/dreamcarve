// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Surfaces from below, and the edge line
//! (`docs/specs/phase-7/two-sided.md`, capabilities 161 and 162,
//! acceptance 198 and 199, S23, S24 and S30;
//! `docs/specs/phase-7/two-sided-design.md`, "The edge line, from both
//! faces" and "Test plan → Surfaces from below (slice 28)").
//!
//! A surface operation is given a side's view of the project and cuts
//! it from above, as it cuts any project. So every claim here is made
//! in the view and held to a closed form of project space brought into
//! the view by the turn's own formula: a point `q` of the bottom view
//! is the project's `Turn::point(q)`, and a height `z` there is the
//! project's `T − z`. The model seen from below is its underside, `T −
//! under(Turn::point(q))`.
//!
//! The shapes are DreamCarve's own, each with a closed form for both
//! faces and for its edge line: a lens (a different curve on each face,
//! a level edge line), the ball in its block (acceptance 199's), and
//! the two-sided spoon (an edge line that climbs along the handle).
//! A cube and a stepped mesa, whose outline is an upright wall, hold
//! the rule for a band of heights (design open question 7).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::{Stood, bare_project, finish_of, mesh_model, place, rough_of, stood};
use crate::heightfield::{Cutter, Heightfield};
use crate::run::{RunLabel, ToolRun};
use crate::surface::parallel::tests::{
    FOUR_TOOLS, NEVER_UNDER_MM, RIDE_MM, add_rect, cuts, inside, positions, probes, profile_of,
    ride, swept,
};
use crate::surface::{Surface, surface_rough_areas};
use crate::toolpath::Toolpath;
use crate::{Warning, WarningCode, generate_surface_finish, generate_surface_rough};
use dc_geometry::mesh::shapes::{self, TwoFaced};
use dc_geometry::{Point, Point3, Polyline, Rect, Transform, TriMesh, Vec2, Vertex};
use dc_project::{
    Board, Boundary, Cleanup, Face, FinishStrategy, Flip, Operation, Project, Sides,
    SurfaceFinishOp, SurfaceRoughOp, ToolId, Turn,
};

pub(super) const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];
pub(super) const FACES: [Face; 2] = [Face::Top, Face::Bottom];

/// How far the edge line a surface reads from a mesh may be from the
/// shape's closed form, mm. A stretch of the outline (0.25 mm) holds
/// one band, from the lowest to the highest the two faces reach within
/// 0.002 mm of it, and its edge line is the band rule's: the middle of
/// the stock's thickness held to the band (the maintainer's decision of
/// 2026-12-07). On a rounded edge, as these shapes have, the band is the
/// facets' lean across that reach, so the line is read at the end of it
/// nearer the middle of the stock, off by up to the whole of it: nothing
/// on the ball, whose equator is the middle of its block; 0.0021 mm on
/// the lens, whose upper cap leans about one in one at its rim, which is
/// below the middle; and up to 0.11 mm round the spoon's bowl, whose
/// edge is above the middle and whose underside drops away from the
/// outline ten times as steeply as its hollowed top. (With the middle of
/// the band, the rule until then, these were 0.0006 mm and 0.054 mm.)
/// The outline a surface works with is the shape's within the thousandth
/// of a millimetre its booleans keep, and a model's numbers are single
/// precision. (One-sided, phase 7 holds a rim, the higher face alone, to
/// 0.05 mm on its ball: `rim::tests::RIM_RISE_MM`.) Both sides read the
/// same line, so this moves where they meet, not whether.
pub(super) const fn edge_read_mm(name: &str) -> f64 {
    if matches!(name.as_bytes(), b"spoon") {
        0.12
    } else {
        0.0025
    }
}

/// How far inside a closed form the cutter may be found, mm: nothing,
/// but for the arithmetic and a model's single precision, which at the
/// spoon's 250 mm is 1.5 × 10⁻⁵ mm in plan.
pub(super) const fn never_under_mm(name: &str) -> f64 {
    if matches!(name.as_bytes(), b"spoon") {
        1e-4
    } else {
        NEVER_UNDER_MM
    }
}

/// A shape with two faces placed in a stock cut from both sides, and
/// its closed forms in project space.
pub(super) struct Sided {
    pub name: &'static str,
    /// Two sides, the shape as model `m1`, instance `s`; no operation.
    pub project: Project,
    pub shape: TwoFaced,
    /// Where the shape's own origin is in plan.
    pub at: Point,
    /// What is added to the shape's own heights.
    lift_mm: f64,
    pub thickness_mm: f64,
    pub turn: Turn,
}

impl Sided {
    /// `shape` in a stock `stock` (width, height, thickness) turned
    /// over by `flip`, its own origin at `at` and its lowest point
    /// `z_bottom_mm` above the stock's bottom, at its own height.
    fn new(
        name: &'static str,
        shape: TwoFaced,
        stock: (f64, f64, f64),
        at: Point,
        z_bottom_mm: f64,
        flip: Flip,
    ) -> Self {
        let mut project = bare_project(stock.0, stock.1, stock.2);
        project.stock.sides = Sides::Two { flip };
        project.models.push(mesh_model("m1", shape.mesh()));
        let bounds = shape.mesh().bounds();
        let outline = Polyline::new(
            shape
                .outline()
                .iter()
                .map(|p| Vertex::line(p.x, p.y))
                .collect(),
            true,
        );
        place(
            &mut project,
            "s",
            Some("m1"),
            vec![outline],
            Transform::translate(at.x, at.y),
            Some((z_bottom_mm, z_bottom_mm + bounds.height_mm())),
        );
        let turn = Turn::of(&project).unwrap();
        Self {
            name,
            project,
            shape,
            at,
            lift_mm: z_bottom_mm - bounds.min.z,
            thickness_mm: stock.2,
            turn,
        }
    }

    fn local(&self, p: Point) -> Point {
        Point::new(p.x - self.at.x, p.y - self.at.y)
    }

    /// The model's top face over `p`, project space.
    fn top_mm(&self, p: Point) -> Option<f64> {
        self.shape
            .top_mm(self.local(p))
            .map(|z_mm| z_mm + self.lift_mm)
    }

    /// The model's underside over `p`, project space.
    fn under_mm(&self, p: Point) -> Option<f64> {
        self.shape
            .under_mm(self.local(p))
            .map(|z_mm| z_mm + self.lift_mm)
    }

    /// The edge line's height at the point of the outline nearest `p`,
    /// project space.
    pub(super) fn edge_mm(&self, p: Point) -> f64 {
        self.shape.edge_mm(self.local(p)) + self.lift_mm
    }

    /// How far `p` is outside the outline, mm; below 0 inside it.
    pub(super) fn beyond_mm(&self, p: Point) -> f64 {
        let q = self.local(p);
        let outline = self.shape.outline();
        let mut nearest_mm = f64::INFINITY;
        for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let length_sq = dx * dx + dy * dy;
            let t = if length_sq > 0.0 {
                (((q.x - a.x) * dx + (q.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            nearest_mm = nearest_mm.min((q.x - a.x - t * dx).hypot(q.y - a.y - t * dy));
        }
        if self.shape.span_mm(q).is_some() {
            -nearest_mm
        } else {
            nearest_mm
        }
    }

    /// The point of project space that the point `q` of `face`'s view
    /// is.
    pub(super) fn in_project(&self, face: Face, q: Point) -> Point {
        match face {
            Face::Top => q,
            Face::Bottom => self.turn.point(q),
        }
    }

    /// The model's face that `face`'s view sees from above, over the
    /// view's point `q`, as a height of the view: the top face, or the
    /// underside turned up.
    pub(super) fn seen_mm(&self, face: Face, q: Point) -> Option<f64> {
        let p = self.in_project(face, q);
        match face {
            Face::Top => self.top_mm(p),
            Face::Bottom => self.under_mm(p).map(|z_mm| self.thickness_mm - z_mm),
        }
    }

    /// The edge line beside the view's point `q`, as a height of
    /// `face`'s view.
    pub(super) fn edge_seen_mm(&self, face: Face, q: Point) -> f64 {
        let e_mm = self.edge_mm(self.in_project(face, q));
        match face {
            Face::Top => e_mm,
            Face::Bottom => self.thickness_mm - e_mm,
        }
    }

    /// How far the view's point `q` is outside the outline.
    pub(super) fn beyond_seen_mm(&self, face: Face, q: Point) -> f64 {
        self.beyond_mm(self.in_project(face, q))
    }

    /// `face`'s view of the project with `ops` on that side, in order.
    pub(super) fn view(&self, face: Face, ops: &[Operation]) -> Project {
        let mut project = self.project.clone();
        project.operations = ops.iter().map(|op| op.clone().with_face(face)).collect();
        project.on_side(face).unwrap()
    }

    /// Finish `op` on `face`, after `rough` when one is given: the view
    /// it is cut in, the operation as the view has it, its surface and
    /// its toolpath.
    pub(super) fn finish(
        &self,
        face: Face,
        rough: Option<&SurfaceRoughOp>,
        op: &SurfaceFinishOp,
    ) -> CutOn {
        let mut ops: Vec<Operation> = rough
            .cloned()
            .map(Operation::SurfaceRough)
            .into_iter()
            .collect();
        ops.push(Operation::SurfaceFinish(op.clone()));
        let view = self.view(face, &ops);
        let Some(Operation::SurfaceFinish(op)) = view.operations.last().cloned() else {
            panic!("the view has its finish");
        };
        let (toolpath, warnings) = generate_surface_finish(&view, &op)
            .unwrap_or_else(|e| panic!("{} {}: {e}", self.name, face.as_str()));
        let surface = Surface::of_finish(&view, &op).unwrap();
        CutOn {
            view,
            surface,
            toolpath,
            warnings,
        }
    }

    /// Rough `op` on `face`, as [`Sided::finish`].
    pub(super) fn rough(&self, face: Face, op: &SurfaceRoughOp) -> CutOn {
        let view = self.view(face, &[Operation::SurfaceRough(op.clone())]);
        let Some(Operation::SurfaceRough(op)) = view.operations.last().cloned() else {
            panic!("the view has its rough");
        };
        let (toolpath, warnings) = generate_surface_rough(&view, &op)
            .unwrap_or_else(|e| panic!("{} {}: {e}", self.name, face.as_str()));
        let surface = Surface::of_rough(&view, &op).unwrap();
        CutOn {
            view,
            surface,
            toolpath,
            warnings,
        }
    }

    /// Points just outside the outline, in project space: off the
    /// middle of each of its sides and off each corner, 0.05, 0.7 and
    /// 2 mm out.
    fn beside(&self) -> Vec<Point> {
        let outline = self.shape.outline();
        let mut out = Vec::new();
        for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let length_mm = dx.hypot(dy);
            if length_mm <= 0.0 {
                continue;
            }
            // Counter-clockwise, so the outside is on the right.
            let (nx, ny) = (dy / length_mm, -dx / length_mm);
            for (x, y) in [((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), (a.x, a.y)] {
                for out_mm in [0.05, 0.7, 2.0] {
                    let p = Point::new(self.at.x + x + nx * out_mm, self.at.y + y + ny * out_mm);
                    if self.beyond_mm(p) > 0.04 {
                        out.push(p);
                    }
                }
            }
        }
        out
    }
}

/// An operation as it was cut on a side.
pub(super) struct CutOn {
    pub view: Project,
    pub surface: Surface,
    pub toolpath: Toolpath,
    pub warnings: Vec<Warning>,
}

/// The lens: a rim circle of 14 mm, 6 mm high above it and 3 mm deep
/// below, off both centre lines of a 60 × 50 × 15 mm stock, from 3 to
/// 12 mm: its edge line is level at 6 mm.
pub(super) fn lens(flip: Flip) -> Sided {
    Sided::new(
        "lens",
        shapes::lens(14.0, 6.0, 3.0, 48, 8),
        (60.0, 50.0, 15.0),
        Point::new(31.0, 24.0),
        3.0,
        flip,
    )
}

/// Acceptance 199's ball in its block: 10 mm in the middle of 60 × 60 ×
/// 26 mm, its equator at 13 mm.
pub(super) fn ball(flip: Flip) -> Sided {
    let (ball, stock) = shapes::ball_in_block();
    Sided::new(
        "ball",
        ball,
        (stock.max.x, stock.max.y, stock.max.z),
        Point::new(0.0, 0.0),
        3.0,
        flip,
    )
}

/// The two-sided spoon, 250 × 60 × 22 mm, off both centre lines of a
/// 270 × 80 × 28 mm stock, from 3.5 to 25.5 mm.
pub(super) fn spoon(flip: Flip) -> Sided {
    Sided::new(
        "spoon",
        shapes::two_sided_spoon(),
        (270.0, 80.0, 28.0),
        Point::new(9.0, 41.0),
        3.5,
        flip,
    )
}

fn three(flip: Flip) -> Vec<Sided> {
    vec![lens(flip), ball(flip), spoon(flip)]
}

/// A Parallel finish of `s` to the model's edge with `tool`, its passes
/// `step_over` of the tool apart, `past_edge_mm` past the edge line.
pub(super) fn to_edge(tool: &str, step_over: f64, past_edge_mm: f64) -> SurfaceFinishOp {
    SurfaceFinishOp {
        boundary: Boundary::ToModelEdge,
        step_over_fraction: Some(step_over),
        past_edge_mm,
        ..finish_of(&["s"], tool)
    }
}

/// A rough of `s` to the model's edge, leaving nothing.
pub(super) fn rough_to_edge(past_edge_mm: f64) -> SurfaceRoughOp {
    SurfaceRoughOp {
        boundary: Boundary::ToModelEdge,
        past_edge_mm,
        ..rough_of(&["s"])
    }
}

/// Every point a cutting move of `toolpath` starts from or ends at.
pub(super) fn cut_points(toolpath: &Toolpath) -> Vec<Point3> {
    cuts(toolpath)
        .into_iter()
        .flat_map(|(a, b, _)| [a, b])
        .collect()
}

/// The lowest cutting point of `toolpath` for which `beyond` is more
/// than `by_mm`.
fn lowest_outside(toolpath: &Toolpath, beyond: &dyn Fn(Point) -> f64, by_mm: f64) -> Option<f64> {
    cut_points(toolpath)
        .into_iter()
        .filter(|p| beyond(p.xy()) > by_mm)
        .map(|p| p.z)
        .reduce(f64::min)
}

/// How far `p` is outside the square of `side_mm` at `at`.
fn beyond_square(p: Point, at: Point, side_mm: f64) -> f64 {
    let dx = (at.x - p.x).max(p.x - at.x - side_mm);
    let dy = (at.y - p.y).max(p.y - at.y - side_mm);
    if dx > 0.0 && dy > 0.0 {
        dx.hypot(dy)
    } else {
        dx.max(dy)
    }
}

/// A 12 mm cube from 3 to 15 mm in 20 mm stock cut from both sides: its
/// outline is an upright wall, a band of heights from 3 to 15 mm.
fn slab(flip: Flip) -> Stood {
    let mut slab = stood(shapes::cube(SLAB_MM), SLAB_AT, 3.0, 20.0);
    slab.project.stock.sides = Sides::Two { flip };
    slab
}

const SLAB_MM: f64 = 12.0;

/// A cube of [`SLAB_MM`] from 14 to 26 mm in 26 mm stock cut from both
/// sides: its wall is wholly above the middle of the stock, 13 mm.
fn high_cube(flip: Flip) -> Stood {
    let mut high = stood(shapes::cube(SLAB_MM), SLAB_AT, 14.0, 26.0);
    high.project.stock.sides = Sides::Two { flip };
    high
}

/// Where [`mesa`] stands.
const MESA_AT: Point = Point::new(50.0, 40.0);

/// A mesa of two steps, 14 mm wide and 5 mm high then 8 mm and 9 mm,
/// from 4 to 13 mm in 20 mm stock cut from both sides: its outline's
/// wall is from 4 to 9 mm, wholly below the middle of the stock, 10 mm.
fn mesa(flip: Flip) -> Stood {
    let mut mesa = stood(
        shapes::stepped_mesa(&[(14.0, 5.0), (8.0, 9.0)], 48),
        MESA_AT,
        4.0,
        20.0,
    );
    mesa.project.stock.sides = Sides::Two { flip };
    mesa
}

/// The top and the bottom of `project`'s model `s`, mm above the bed.
fn model_heights(project: &Project) -> (f64, f64) {
    let instance = project
        .instances
        .iter()
        .find(|i| i.id.as_str() == "s")
        .expect("the model's instance");
    (
        instance.z_top_mm.expect("its top"),
        instance.z_bottom_mm.expect("its bottom"),
    )
}
const SLAB_AT: Point = Point::new(44.0, 34.0);

/// The design's rule, on the surface every reader makes. With one side
/// the surface beside a model continues at its rim, the highest the
/// mesh reaches at its outline, as it did: the ball's first band above
/// its equator leans, so its rim is read a facet's rise above 13 mm,
/// and a cube's is its top. With two sides and the boundary *To the
/// model's edge* it continues at the edge line: where the mesh reaches
/// a band of heights at the outline, the middle of the stock's
/// thickness where the band crosses it, else the end of the band
/// nearest that middle (the maintainer's band rule of 2026-12-07). On
/// the ball, centred in its block, that is the equator itself; on a
/// cube from 3 to 15 mm in 20 mm stock, 10 mm, the middle of the stock;
/// less *Past the edge line*, and never below the operation's floor or
/// above the stock top. *Around the model, down to its base* continues
/// nothing, with one side or two.
#[test]
fn the_edge_is_mid_stock_within_the_band_and_the_rim_is_unchanged() {
    let sided = ball(Flip::LeftToRight);
    let op = to_edge("t2", 0.4, 0.0);
    let mut one_sided = sided.project.clone();
    one_sided.stock.sides = Sides::One;
    let rim = Surface::of_finish(&one_sided, &op).unwrap();
    let edge = Surface::of_finish(&sided.project, &op).unwrap();
    let around = Surface::of_finish(
        &sided.project,
        &SurfaceFinishOp {
            boundary: Boundary::AroundModel,
            ..op.clone()
        },
    )
    .unwrap();
    let mut asked = 0;
    for p in sided.beside() {
        asked += 1;
        let rim_mm = rim.continued_at(p).unwrap();
        assert!(
            rim_mm > 13.0 + 0.01 && rim_mm <= 13.0 + 0.05,
            "one side at {p:?}: the rim is read at {rim_mm}"
        );
        let edge_mm = edge.continued_at(p).unwrap();
        assert!(
            (edge_mm - 13.0).abs() <= 1e-5,
            "two sides at {p:?}: the edge line is read at {edge_mm}"
        );
        assert!((edge.floor_at(p) - edge_mm).abs() <= 1e-12);
        assert_eq!(edge.edge_at(p), Some(edge_mm));
        assert_eq!(rim.edge_at(p), None, "one side reads no edge line");
        assert_eq!(around.continued_at(p), None, "around the model");
        assert_eq!(around.edge_at(p), None, "around the model");
    }
    assert!(asked > 200, "{asked} points");
    // Inside the outline there is the model, and no edge line.
    assert_eq!(edge.continued_at(Point::new(30.0, 30.0)), None);
    assert_eq!(edge.edge_at(Point::new(30.0, 30.0)), None);

    // An upright wall from 3 to 15 mm in 20 mm stock.
    let slab = slab(Flip::LeftToRight);
    let beside = Point::new(SLAB_AT.x - 1.5, SLAB_AT.y + 5.0);
    let at = |project: &Project, past_edge_mm: f64| {
        Surface::of_finish(project, &to_edge("t2", 0.4, past_edge_mm))
            .unwrap()
            .continued_at(beside)
            .unwrap()
    };
    let mut one_sided = slab.project.clone();
    one_sided.stock.sides = Sides::One;
    assert!(
        (at(&one_sided, 0.0) - 15.0).abs() <= 1e-9,
        "one side: its top"
    );
    // With one side *Past the edge line* is not read at all.
    assert!((at(&one_sided, 1.5) - 15.0).abs() <= 1e-9);
    assert!((at(&slab.project, 0.0) - 10.0).abs() <= 1e-6, "two sides");
    assert!((at(&slab.project, 1.5) - 8.5).abs() <= 1e-6, "1.5 mm past");
    assert!((at(&slab.project, -2.0) - 12.0).abs() <= 1e-6, "2 mm short");
    // Never below the floor, the model's own bottom, or above the top.
    assert!((at(&slab.project, 100.0) - 3.0).abs() <= 1e-9);
    assert!((at(&slab.project, -100.0) - 20.0).abs() <= 1e-9);
    // The bottom's view reads the same line from the other face.
    let view = slab.project.on_side(Face::Bottom).unwrap();
    let turn = Turn::of(&slab.project).unwrap();
    let seen = Surface::of_finish(&view, &to_edge("t2", 0.4, 0.0))
        .unwrap()
        .continued_at(turn.point(beside))
        .unwrap();
    assert!((seen - 10.0).abs() <= 1e-6, "from below: {seen}");
}

/// Why the two sides meet: each side's view reads the edge line from
/// the mesh it holds, and the bottom's is the top's turned over. For
/// the lens, the ball, the spoon and the cube, both flips, at points
/// all round the outline: the height the bottom view continues at is
/// the thickness less the top view's, within 10⁻⁹ mm, and both are the
/// shape's closed form within [`edge_read_mm`]. With 0.75 mm past the
/// line on the top and 0.5 mm short of it on the bottom the two leave
/// a web of `−(0.75 − 0.5)` mm: an overlap of a quarter millimetre,
/// whatever the facets.
#[test]
fn the_two_sides_read_one_edge_line() {
    for flip in FLIPS {
        for sided in three(flip) {
            let surface = |face: Face, past_edge_mm: f64| {
                let view = sided.view(
                    face,
                    &[Operation::SurfaceFinish(to_edge("t2", 0.4, past_edge_mm))],
                );
                let Some(Operation::SurfaceFinish(op)) = view.operations.first() else {
                    panic!("the view has its finish");
                };
                Surface::of_finish(&view, op).unwrap()
            };
            let (top, bottom) = (surface(Face::Top, 0.0), surface(Face::Bottom, 0.0));
            let (past, short) = (surface(Face::Top, 0.75), surface(Face::Bottom, -0.5));
            let t_mm = sided.thickness_mm;
            let (mut asked, mut worst_mm) = (0, 0.0_f64);
            for p in sided.beside() {
                let q = sided.turn.point(p);
                let (Some(e_top), Some(e_bottom)) = (top.continued_at(p), bottom.continued_at(q))
                else {
                    panic!("{} {flip:?}: no edge line at {p:?}", sided.name);
                };
                asked += 1;
                assert!(
                    (e_bottom - (t_mm - e_top)).abs() <= 1e-9,
                    "{} {flip:?} at {p:?}: {e_top} from above, {e_bottom} from below",
                    sided.name
                );
                worst_mm = worst_mm.max((e_top - sided.edge_mm(p)).abs());
                assert!(
                    (e_top - sided.edge_mm(p)).abs() <= edge_read_mm(sided.name),
                    "{} {flip:?} at {p:?}: read {e_top}, the edge line is at {}",
                    sided.name,
                    sided.edge_mm(p)
                );
                let web_mm =
                    past.continued_at(p).unwrap() - (t_mm - short.continued_at(q).unwrap());
                assert!(
                    (web_mm + 0.25).abs() <= 1e-9,
                    "{} {flip:?} at {p:?}: a web of {web_mm}",
                    sided.name
                );
            }
            assert!(asked > 100, "{}: {asked} points", sided.name);
            eprintln!(
                "EDGE {} {flip:?}: read within {worst_mm:.5} mm of the closed form at {asked} points",
                sided.name
            );
        }
        // Upright walls (the band rule of 2026-12-07): the cube across
        // the middle of its stock at the middle, 10 mm from either face;
        // the cube above it at its foot, 14 mm; the mesa below it at its
        // wall's top, 9 mm. One plane of the stock from both faces.
        for (name, walled, edge_mm, middle) in [
            (
                "cube across the middle",
                slab(flip),
                10.0,
                SLAB_AT + Vec2::new(SLAB_MM / 2.0, SLAB_MM / 2.0),
            ),
            (
                "cube above the middle",
                high_cube(flip),
                14.0,
                SLAB_AT + Vec2::new(SLAB_MM / 2.0, SLAB_MM / 2.0),
            ),
            ("mesa below the middle", mesa(flip), 9.0, MESA_AT),
        ] {
            let turn = Turn::of(&walled.project).unwrap();
            let t_mm = walled.project.stock.thickness_mm.unwrap();
            let op = to_edge("t2", 0.4, 0.0);
            let top = Surface::of_finish(&walled.project.on_side(Face::Top).unwrap(), &op).unwrap();
            let bottom =
                Surface::of_finish(&walled.project.on_side(Face::Bottom).unwrap(), &op).unwrap();
            for k in 0..40 {
                let a = f64::from(k) * std::f64::consts::TAU / 40.0;
                let p = Point::new(middle.x + 16.0 * a.cos(), middle.y + 16.0 * a.sin());
                let (e_top, e_bottom) = (
                    top.edge_at(p).unwrap(),
                    bottom.edge_at(turn.point(p)).unwrap(),
                );
                assert!((e_top - edge_mm).abs() <= 1e-6, "{name}, {flip:?}: {e_top}");
                assert!(
                    (e_bottom - (t_mm - e_top)).abs() <= 1e-9,
                    "{name}, {flip:?}: {e_top} from above, {e_bottom} from below"
                );
                assert_eq!(top.continued_at(p), Some(e_top), "{name}, {flip:?}");
            }
        }
    }
}

/// Acceptance 198, S24 from both faces. On the lens, whose two faces
/// are different curves, with each of the four cutters and both flips:
/// the top's finish follows the upper cap and the bottom's the lower.
/// No point of the cutter's true shape is in the exact solid anywhere
/// along any cutting move, link or plunge of either side (the bottom's
/// held to the underside turned up by the turn's own formula; within
/// [`NEVER_UNDER_MM`], the one-sided tests' tolerance); every cutter
/// location of the bottom, turned back into project space, is on or
/// below the underside; and wherever its axis is over the model each
/// side's cutter is within [`RIDE_MM`] of touching its face, as phase 7
/// holds a one-sided finish.
#[test]
fn each_side_sees_its_own_face() {
    let mut failed = Vec::new();
    for flip in FLIPS {
        let sided = lens(flip);
        for (name, tool, step_over) in FOUR_TOOLS {
            for face in FACES {
                let case = format!("{name} on the {} side, {flip:?}", face.as_str());
                let cut = sided.finish(face, None, &to_edge(tool, step_over, 0.0));
                let tip = *cut.surface.tip();
                let model = |q: Point| sided.seen_mm(face, q).unwrap_or(f64::NEG_INFINITY);
                let found = swept(&cut.toolpath, &tip, &model);
                if found.deepest_mm > NEVER_UNDER_MM {
                    failed.push(format!(
                        "{case}: {:.7} mm into the lens at {:?}",
                        found.deepest_mm, found.at
                    ));
                }
                // The cutter locations themselves, in project space.
                let mut over = 0;
                for at in positions(&cut.toolpath) {
                    let (p, z_mm) = match face {
                        Face::Top => (at.xy(), at.z),
                        Face::Bottom => {
                            let back = sided.turn.point3(at);
                            (back.xy(), back.z)
                        }
                    };
                    match face {
                        Face::Top => {
                            if let Some(top_mm) = sided.top_mm(p) {
                                over += 1;
                                assert!(z_mm >= top_mm - NEVER_UNDER_MM, "{case}: {at:?}");
                            }
                        }
                        Face::Bottom => {
                            if let Some(under_mm) = sided.under_mm(p) {
                                over += 1;
                                assert!(z_mm <= under_mm + NEVER_UNDER_MM, "{case}: {at:?}");
                            }
                        }
                    }
                }
                assert!(over > 200, "{case}: {over} locations over the lens");
                // How near: against the face and the edge line beside it.
                let ground = |q: Point| {
                    sided
                        .seen_mm(face, q)
                        .unwrap_or_else(|| sided.edge_seen_mm(face, q))
                };
                let (probes, profile) = (probes(&tip), profile_of(&tip));
                let mut last = Point::new(f64::INFINITY, f64::INFINITY);
                let (mut normal_mm, mut gentle_mm) = (0.0_f64, 0.0_f64);
                for at in positions(&cut.toolpath) {
                    if sided.beyond_seen_mm(face, at.xy()) > -0.5 || at.xy().distance_to(last) < 0.1
                    {
                        continue;
                    }
                    last = at.xy();
                    let here = ride(&tip, &probes, &profile, at, &ground);
                    normal_mm = normal_mm.max(here.normal_mm);
                    if here.slope <= 1.0 {
                        gentle_mm = gentle_mm.max(here.up_mm);
                    }
                }
                eprintln!(
                    "FACE lens {case}: deepest {:.7}; off the face {normal_mm:.4} along the normal, {gentle_mm:.4} straight up",
                    found.deepest_mm
                );
                if normal_mm > RIDE_MM || gentle_mm > RIDE_MM {
                    failed.push(format!(
                        "{case}: {normal_mm:.4} mm off its face along the normal, {gentle_mm:.4} straight up"
                    ));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// S24 and S23 from below, on all three shapes and both flips, with the
/// ball nose: a finish of each strategy, on the bottom and on the top.
/// No point of the cutter is in the exact solid as that side sees it;
/// outside the outline no cutter location is lower than the edge line
/// less *Past the edge line* (within [`edge_read_mm`]), and the finish
/// does come down to it; and nothing is under the view's bed.
///
/// How near it comes: a Waterline's lowest ring is a level, within its
/// step of the line. A Parallel pass past the line has its ball beside
/// the model's edge as beside a wall, and reaches the bottom of it only
/// where its centre is a radius out, the edge of where it may be: within
/// 0.3 mm here.
#[test]
fn no_finish_gouges_the_face_it_sees_or_passes_the_edge_line() {
    let strategies = |past_edge_mm: f64| {
        let parallel = to_edge("t2", 0.4, past_edge_mm);
        vec![
            ("parallel", parallel.clone()),
            (
                "waterline",
                SurfaceFinishOp {
                    strategy: FinishStrategy::Waterline,
                    step_down_mm: Some(1.0),
                    adaptive: true,
                    ..parallel.clone()
                },
            ),
            (
                "constant scallop",
                SurfaceFinishOp {
                    strategy: FinishStrategy::ConstantScallop,
                    ..parallel
                },
            ),
        ]
    };
    let mut failed = Vec::new();
    for flip in FLIPS {
        for sided in three(flip) {
            for past_edge_mm in [0.0, 0.8] {
                for (strategy, op) in strategies(past_edge_mm) {
                    // The spoon is cut by every strategy with nothing
                    // past the line and by Parallel past it, turned over
                    // left to right; front to back, by Parallel.
                    if sided.name == "spoon"
                        && strategy != "parallel"
                        && (past_edge_mm > 0.0 || flip == Flip::FrontToBack)
                    {
                        continue;
                    }
                    for face in FACES {
                        let case = format!(
                            "{} {strategy} on the {} side, {flip:?}, {past_edge_mm} past",
                            sided.name,
                            face.as_str()
                        );
                        let cut = sided.finish(face, None, &op);
                        let model = |q: Point| sided.seen_mm(face, q).unwrap_or(0.0);
                        let found = swept(&cut.toolpath, cut.surface.tip(), &model);
                        if found.deepest_mm > never_under_mm(sided.name) {
                            failed.push(format!(
                                "{case}: {:.7} mm into the model at {:?}",
                                found.deepest_mm, found.at
                            ));
                        }
                        let (mut beside, mut least_mm, mut reached_mm) =
                            (0, f64::INFINITY, f64::INFINITY);
                        for p in cut_points(&cut.toolpath) {
                            if sided.beyond_seen_mm(face, p.xy()) <= 0.01 {
                                continue;
                            }
                            beside += 1;
                            let over_mm = p.z - (sided.edge_seen_mm(face, p.xy()) - past_edge_mm);
                            least_mm = least_mm.min(over_mm);
                            if sided.beyond_seen_mm(face, p.xy()) > 1.0 {
                                reached_mm = reached_mm.min(over_mm);
                            }
                        }
                        eprintln!(
                            "EDGE {case}: deepest {:.7}; beside the model from {least_mm:.4} above the line, down to {reached_mm:.4} above it",
                            found.deepest_mm
                        );
                        if beside < 20 {
                            failed.push(format!("{case}: {beside} points beside the model"));
                        }
                        if least_mm < -edge_read_mm(sided.name) {
                            failed.push(format!("{case}: {:.4} mm past where it stops", -least_mm));
                        }
                        let comes_to_mm = match (strategy, past_edge_mm > 0.0) {
                            ("waterline", _) => 1.0,
                            ("parallel", true) => 0.3,
                            _ => 0.15,
                        };
                        if reached_mm > comes_to_mm {
                            failed.push(format!(
                                "{case}: comes down only to {reached_mm:.4} mm above the line"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The stock both sides leave, as two heightfields cut with the ball
/// nose's own shape: the top's in project space, the bottom's in its
/// view. `web` is what is left between them at each cell of the ring
/// round the model where both sides' cutters go, from half a millimetre
/// outside its outline to `out_to_mm` outside it: the top field's height
/// plus the bottom field's at the mirrored cell, less the thickness.
struct Web {
    /// The thickest and the thinnest left anywhere in the ring, mm;
    /// below 0 where the two cuts overlap.
    most_mm: f64,
    least_mm: f64,
    cells: usize,
}

/// The ball nose `t2` as the test heightfield cuts it.
pub(super) const BALL_NOSE: Cutter = Cutter::TaperedBall {
    tip_radius_mm: 1.5875,
    slope: 0.0,
    cap_radius_mm: 1.5875,
};

fn web_of(sided: &Sided, top: &CutOn, bottom: &CutOn, out_to_mm: f64, cutter: Cutter) -> Web {
    const CELL_MM: f64 = 0.25;
    let stock = &sided.project.stock;
    let bounds = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(stock.width_mm, stock.height_mm),
    };
    let field_of = |cut: &CutOn| {
        let mut field = Heightfield::new(bounds, CELL_MM, sided.thickness_mm, None);
        let run = ToolRun {
            label: RunLabel::Main,
            tool: ToolId::new("t2"),
            toolpath: cut.toolpath.clone(),
            board: Board::Female,
        };
        field.cut_runs(&[run], |_| cutter);
        field
    };
    let (above, below) = (field_of(top), field_of(bottom));
    let (nx, ny) = above.size();
    let mut web = Web {
        most_mm: f64::NEG_INFINITY,
        least_mm: f64::INFINITY,
        cells: 0,
    };
    for j in 0..ny {
        for i in 0..nx {
            let p = above.cell(i, j);
            let q = sided.turn.point(p);
            // The stock's sides are whole cells, so the mirrored cell
            // is a cell.
            let (mi, mj) = match sided.turn.flip() {
                Flip::LeftToRight => (nx - 1 - i, j),
                Flip::FrontToBack => (i, ny - 1 - j),
            };
            assert!(below.cell(mi, mj).distance_to(q) < 1e-9);
            if sided.beyond_mm(p) < 2.0 * CELL_MM
                || sided.beyond_mm(p) > out_to_mm
                || !top.surface.domain_holds(p, 0.0)
                || !bottom.surface.domain_holds(q, 0.0)
            {
                continue;
            }
            let left_mm = above.z_mm(i, j) + below.z_mm(mi, mj) - sided.thickness_mm;
            web.cells += 1;
            web.most_mm = web.most_mm.max(left_mm);
            web.least_mm = web.least_mm.min(left_mm);
        }
    }
    web
}

/// What a ball nose of radius `r` whose passes are `s` apart can leave
/// standing beside a model's outline on a level floor, mm: `r − √(r² −
/// s²)`. Where a pass runs along the outline the nearest pass that is
/// outside it may be a whole spacing away, not half of one.
pub(super) fn ridge_mm(radius_mm: f64, spacing_mm: f64) -> f64 {
    radius_mm - (radius_mm * radius_mm - spacing_mm * spacing_mm).sqrt()
}

/// How far above its edge line each side may stop on a shape whose
/// edge line is not level, mm: a cutter is dropped on cells that each
/// hold the highest the line is near them, so on a line that climbs it
/// stands off by the climb across a cell and a stretch. Nothing on the
/// lens and the ball, whose lines are level.
const fn climb_mm(name: &str) -> f64 {
    if matches!(name.as_bytes(), b"spoon") {
        0.12
    } else {
        0.0
    }
}

/// Acceptance 199, and no fin. The lens, the ball and the spoon, a
/// finish of the ball nose on each side, and what the two leave between
/// them in the ring round the model, from half a millimetre outside its
/// outline to a tip's radius outside it, cut into two heightfields with
/// the cutter's true shape. The lens, whose edge is not upright, is
/// finished by Parallel passes 0.3175 mm apart; the ball and the spoon,
/// whose edges are, by a Waterline, whose rings run along them. (Beside
/// an upright edge a Parallel pass has its ball at the foot of the wall
/// only where its centre is a radius out, the very edge of where it may
/// be, and its passes fall there only here and there: on the ball it
/// leaves up to 1.5 mm between the sides whatever is set past the
/// line. That is what the cleanup's walls and a Waterline are for, with
/// one side as with two.)
///
/// - **With *Past the edge line* 0 neither side crosses the line**: no
///   cutter location outside the outline is past it, and nowhere do the
///   two cuts overlap (both within the reading, [`edge_read_mm`]).
/// - **What is left at 0.** Where the model's edge is not upright (the
///   lens) the two cuts meet: the fin is the ridge between passes, at
///   most twice [`ridge_mm`] (0.032 mm a side for this tool and
///   spacing) and the reading. Where it is upright (the ball's equator,
///   the spoon's rim) a ball cannot reach the foot of the wall it is
///   beside, and each side leaves a fillet there of its tip's radius at
///   most. It is the cutter's shape, and no misalignment.
/// - **The fin bound**, a side: the tip's radius, [`ridge_mm`],
///   [`climb_mm`] and the reading. With each side that far past the
///   line nothing is left anywhere in the ring: the stock is cut
///   through all round.
/// - On the ball, 1 mm past on each side: the two sides' lowest cutter
///   locations overlap by 2 mm, and nothing overlaps by more; 1 mm
///   short on each: a band 2 mm thick is left all round, no thinner
///   anywhere.
#[test]
fn past_the_edge_line_overlaps_or_leaves_a_band() {
    const STEP_OVER: f64 = 0.1;
    const TIP_MM: f64 = 1.5875;
    let ridge_mm = ridge_mm(TIP_MM, STEP_OVER * 3.175);
    assert!((ridge_mm - 0.0321).abs() < 1e-3, "{ridge_mm}");
    for flip in FLIPS {
        for sided in three(flip) {
            // The spoon, the largest, with one flip.
            if sided.name == "spoon" && flip == Flip::LeftToRight {
                continue;
            }
            let read_mm = edge_read_mm(sided.name);
            let bound_mm = TIP_MM + ridge_mm + climb_mm(sided.name) + read_mm;
            // Both sides `past_edge_mm` past the line: what is left, and
            // the lowest each side's cutter is outside the outline,
            // above where it stops.
            let both = |past_edge_mm: f64| {
                let op = if sided.name == "lens" {
                    to_edge("t2", STEP_OVER, past_edge_mm)
                } else {
                    SurfaceFinishOp {
                        strategy: FinishStrategy::Waterline,
                        step_down_mm: Some(0.5),
                        adaptive: true,
                        ..to_edge("t2", STEP_OVER, past_edge_mm)
                    }
                };
                let (top, bottom) = (
                    sided.finish(Face::Top, None, &op),
                    sided.finish(Face::Bottom, None, &op),
                );
                let mut reached = [f64::INFINITY; 2];
                for (side, face, cut) in [(0, Face::Top, &top), (1, Face::Bottom, &bottom)] {
                    for p in cut_points(&cut.toolpath) {
                        if sided.beyond_seen_mm(face, p.xy()) > 0.01 {
                            let over_mm = p.z - (sided.edge_seen_mm(face, p.xy()) - past_edge_mm);
                            assert!(
                                over_mm >= -read_mm,
                                "{} {flip:?}, the {} side, {past_edge_mm} past: {p:?} is {} mm past where it stops",
                                sided.name,
                                face.as_str(),
                                -over_mm
                            );
                            reached[side] = reached[side].min(over_mm);
                        }
                    }
                }
                (web_of(&sided, &top, &bottom, TIP_MM, BALL_NOSE), reached)
            };
            let (meeting, _) = both(0.0);
            eprintln!(
                "FIN {} {flip:?}: at 0 the web is {:.4} to {:.4} mm over {} cells; the bound a side is {bound_mm:.4}",
                sided.name, meeting.least_mm, meeting.most_mm, meeting.cells
            );
            assert!(
                meeting.cells > 300,
                "{}: {} cells",
                sided.name,
                meeting.cells
            );
            assert!(
                meeting.least_mm >= -2.0 * read_mm,
                "{} {flip:?}: the sides overlap by {} mm at 0",
                sided.name,
                -meeting.least_mm
            );
            let most_mm = if sided.name == "lens" {
                2.0 * (ridge_mm + read_mm)
            } else {
                2.0 * bound_mm
            };
            assert!(
                meeting.most_mm <= most_mm,
                "{} {flip:?}: a fin of {} mm at 0",
                sided.name,
                meeting.most_mm
            );
            let (through, _) = both(bound_mm);
            eprintln!(
                "FIN {} {flip:?}: at {bound_mm:.4} past the web is {:.4} to {:.4} mm",
                sided.name, through.least_mm, through.most_mm
            );
            assert!(
                through.most_mm <= 0.0,
                "{} {flip:?}: {} mm left with each side {bound_mm} past the line",
                sided.name,
                through.most_mm
            );
            if sided.name != "ball" {
                continue;
            }
            let (overlap, reached) = both(1.0);
            // A ball 1 mm past the line is beside the equator as beside
            // a wall, and at the bottom only where its centre is far
            // enough out: within 0.3 mm of it, as a Parallel pass falls.
            assert!(
                reached.iter().all(|over_mm| *over_mm <= 0.3),
                "{flip:?}: 1 mm past, the sides come down to {reached:?} above where they stop"
            );
            assert!(
                overlap.least_mm >= -2.0 - 2.0 * read_mm,
                "{flip:?}: 1 mm past overlaps by {}",
                -overlap.least_mm
            );
            let (band, reached) = both(-1.0);
            assert!(
                reached.iter().all(|over_mm| *over_mm <= read_mm),
                "{flip:?}: 1 mm short, the sides come down to {reached:?} above where they stop"
            );
            eprintln!(
                "FIN ball {flip:?}: 1 mm past the web is {:.4} to {:.4}; 1 mm short, {:.4} to {:.4}",
                overlap.least_mm, overlap.most_mm, band.least_mm, band.most_mm
            );
            assert!(
                band.least_mm >= 2.0 - 2.0 * read_mm && band.most_mm <= 2.0 + 2.0 * bound_mm,
                "{flip:?}: 1 mm short leaves {} to {}",
                band.least_mm,
                band.most_mm
            );
        }
    }
}

/// The band rule (design open question 7, the maintainer's decision of
/// 2026-12-07), on the moves. A model with an upright wall at its
/// outline is cut round to the middle of the stock's thickness where
/// the wall crosses it, and to the end of the wall nearest that middle
/// where the wall is wholly above or below it:
///
/// - a cube from 3 to 15 mm in 20 mm stock straddles the middle: 10 mm
///   from either face;
/// - a cube from 14 to 26 mm in 26 mm stock stands wholly above the
///   middle, 13 mm: its foot, 14 mm above the bed from the top and 12 mm
///   from the bottom;
/// - a stepped mesa whose outline's wall is from 4 to 9 mm, in 20 mm
///   stock, is wholly below it: the wall's top, 9 mm.
///
/// From each side the rough, the three finish strategies and the
/// cleanup cut round it there and no further; the rough's ring stops
/// within a step-down of it, and a Waterline and the cleanup come down
/// to it exactly. 1 mm past the line, 1 mm lower from each side. And
/// the deeper of the two sides' cuts round the model is never deeper
/// than with the middle of the wall, the rule this replaced.
#[test]
fn a_wall_is_cut_to_mid_stock_or_its_nearest_end_from_each_side() {
    let finishes = |past_edge_mm: f64| {
        let parallel = to_edge("t2", 0.4, past_edge_mm);
        vec![
            ("parallel", parallel.clone()),
            (
                "waterline",
                SurfaceFinishOp {
                    strategy: FinishStrategy::Waterline,
                    step_down_mm: Some(1.0),
                    adaptive: true,
                    ..parallel.clone()
                },
            ),
            (
                "constant scallop",
                SurfaceFinishOp {
                    strategy: FinishStrategy::ConstantScallop,
                    ..parallel.clone()
                },
            ),
            (
                "cleanup",
                SurfaceFinishOp {
                    cleanup: Some(Cleanup {
                        walls: true,
                        floors: true,
                    }),
                    tool: ToolId::new("t1"),
                    ..parallel
                },
            ),
        ]
    };
    type Beyond = Box<dyn Fn(Point) -> f64>;
    for flip in FLIPS {
        // (name, the model, the edge line, the middle of the wall, how
        // far a point is outside the outline)
        let cases: Vec<(&str, Stood, f64, f64, Beyond)> = vec![
            (
                "cube across the middle",
                slab(flip),
                10.0,
                9.0,
                Box::new(|p| beyond_square(p, SLAB_AT, SLAB_MM)),
            ),
            (
                "cube above the middle",
                high_cube(flip),
                14.0,
                20.0,
                Box::new(|p| beyond_square(p, SLAB_AT, SLAB_MM)),
            ),
            (
                "mesa below the middle",
                mesa(flip),
                9.0,
                6.5,
                // The mesa's outline is a polygon of 48 sides inside
                // its circle.
                Box::new(move |p| p.distance_to(MESA_AT) - 14.0),
            ),
        ];
        for (name, stood, edge_mm, middle_of_wall_mm, beyond) in cases {
            let turn = Turn::of(&stood.project).unwrap();
            let t_mm = stood.project.stock.thickness_mm.unwrap();
            // Each side's deepest cut round the model, from its own face,
            // and the deeper of the two: never more than with the middle
            // of the wall.
            let deepest = |e_mm: f64| (t_mm - e_mm).max(e_mm);
            assert!(
                deepest(edge_mm) <= deepest(middle_of_wall_mm),
                "{name}: {} deep against {}",
                deepest(edge_mm),
                deepest(middle_of_wall_mm)
            );
            for past_edge_mm in [0.0, 1.0] {
                for face in FACES {
                    // Never below the operation's floor, the model's
                    // lowest point as the side sees it: a wall wholly
                    // above the middle has its foot there from the top.
                    let (z_top_mm, z_bottom_mm) = model_heights(&stood.project);
                    let (edge_seen_mm, floor_mm) = match face {
                        Face::Top => (edge_mm, z_bottom_mm),
                        Face::Bottom => (t_mm - edge_mm, t_mm - z_top_mm),
                    };
                    let stops_mm = (edge_seen_mm - past_edge_mm).max(floor_mm);
                    let beyond_seen = |q: Point| match face {
                        Face::Top => beyond(q),
                        Face::Bottom => beyond(turn.point(q)),
                    };
                    let case = format!(
                        "{name} from the {}, {flip:?}, {past_edge_mm} past",
                        face.as_str()
                    );
                    let rough = rough_to_edge(past_edge_mm);
                    let mut project = stood.project.clone();
                    project.operations =
                        vec![Operation::SurfaceRough(rough.clone()).with_face(face)];
                    let view = project.on_side(face).unwrap();
                    let Some(Operation::SurfaceRough(op)) = view.operations.first() else {
                        panic!("the view has its rough");
                    };
                    let (toolpath, _) = generate_surface_rough(&view, op).unwrap();
                    let lowest = cut_points(&toolpath)
                        .into_iter()
                        .map(|p| p.z)
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        lowest >= stops_mm - 1e-6,
                        "{case}: the rough cuts at {lowest}"
                    );
                    let ring = lowest_outside(&toolpath, &beyond_seen, 1.0)
                        .unwrap_or_else(|| panic!("{case}: the rough cuts nothing round it"));
                    // The end mill steps down 2 mm.
                    assert!(
                        ring <= stops_mm + 2.0 + 1e-6,
                        "{case}: the ring stops at {ring}"
                    );

                    for (strategy, finish) in finishes(past_edge_mm) {
                        let mut project = stood.project.clone();
                        project.operations = vec![
                            Operation::SurfaceRough(rough.clone()).with_face(face),
                            Operation::SurfaceFinish(finish).with_face(face),
                        ];
                        let view = project.on_side(face).unwrap();
                        let Some(Operation::SurfaceFinish(op)) = view.operations.last() else {
                            panic!("the view has its finish");
                        };
                        let (toolpath, _) = generate_surface_finish(&view, op)
                            .unwrap_or_else(|e| panic!("{case}, {strategy}: {e}"));
                        let outside = lowest_outside(&toolpath, &beyond_seen, 0.05)
                            .unwrap_or_else(|| panic!("{case}, {strategy}: nothing outside"));
                        assert!(
                            outside >= stops_mm - 1e-6,
                            "{case}, {strategy}: {outside}, under where it stops at {stops_mm}"
                        );
                        // A Waterline's rings and the cleanup's pass
                        // run along the wall, at its foot. A Parallel
                        // or a Constant scallop pass has its ball at
                        // the foot of a wall only where its centre is
                        // a radius out, the edge of where it may be,
                        // and is not held to reach it, with one side
                        // or two.
                        if matches!(strategy, "waterline" | "cleanup") {
                            assert!(
                                outside <= stops_mm + 1e-6,
                                "{case}, {strategy}: comes down only to {outside}, not {stops_mm}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// With one side nothing changed: the same cube in the same stock, cut
/// from one side, has nothing cut round it below its top, its rim, by
/// the rough or by a finish, whatever *Past the edge line* says (a
/// validation error with one side, and never read).
#[test]
fn a_one_sided_project_is_cut_to_its_rim_as_before() {
    let mut slab = slab(Flip::LeftToRight);
    slab.project.stock.sides = Sides::One;
    let beyond = |p: Point| beyond_square(p, SLAB_AT, SLAB_MM);
    let mut paths = Vec::new();
    for past_edge_mm in [0.0, 2.0] {
        let (rough, _) =
            generate_surface_rough(&slab.project, &rough_to_edge(past_edge_mm)).unwrap();
        let (finish, _) =
            generate_surface_finish(&slab.project, &to_edge("t2", 0.4, past_edge_mm)).unwrap();
        for toolpath in [&rough, &finish] {
            let lowest = lowest_outside(toolpath, &beyond, 0.0).expect("cuts beside the cube");
            assert!((lowest - 15.0).abs() <= 1e-6, "{lowest}");
        }
        paths.push((rough, finish));
    }
    assert_eq!(paths[0], paths[1], "past the edge line is not read");
}

/// `mesh` turned over by hand: every corner by the table of the design
/// ("One mirror"), written out here and not taken from `Turn`. A half
/// turn is a rotation, so the triangles are as they were.
fn turned_by_hand(mesh: &TriMesh, flip: Flip, (w, h, t): (f64, f64, f64)) -> TriMesh {
    let positions = mesh
        .positions()
        .iter()
        .map(|p| match flip {
            Flip::LeftToRight => Point3::new(w - p.x, p.y, t - p.z),
            Flip::FrontToBack => Point3::new(p.x, h - p.y, t - p.z),
        })
        .collect();
    TriMesh::new(positions, mesh.triangles().to_vec()).unwrap()
}

/// S30 for the surface operations. A rough and each finish strategy on
/// the bottom of a project are the same operations on the top of the
/// project whose model was turned over by hand: the mesh's corners and
/// the outline's by the design's table, written out in this test, with
/// nothing of `Turn` or of a view. The two toolpaths cut the same
/// stock: each cutting point of either is within 0.05 mm of the other's
/// path in space (the model is stored in single precision twice over,
/// once turned and once not, so the moves need not match one for one;
/// a Waterline's ring at the model's very top, a point, is left out).
/// On the lens, both flips.
#[test]
fn a_bottom_surface_operation_is_the_top_one_of_the_turned_model() {
    for flip in FLIPS {
        let sided = lens(flip);
        let stock = (60.0, 50.0, 15.0);
        // The lens as it stands in the project, turned by hand.
        let placed = sided
            .shape
            .mesh()
            .map(&dc_geometry::Affine3::translate(
                sided.at.x,
                sided.at.y,
                sided.lift_mm,
            ))
            .unwrap();
        let by_hand = turned_by_hand(&placed, flip, stock);
        let mut mirrored = bare_project(stock.0, stock.1, stock.2);
        mirrored.stock.sides = Sides::Two { flip };
        mirrored.models.push(mesh_model("m1", &by_hand));
        let outline: Vec<Vertex> = sided
            .shape
            .outline()
            .iter()
            .rev()
            .map(|p| {
                let (x, y) = (p.x + sided.at.x, p.y + sided.at.y);
                match flip {
                    Flip::LeftToRight => Vertex::line(stock.0 - x, y),
                    Flip::FrontToBack => Vertex::line(x, stock.1 - y),
                }
            })
            .collect();
        let bounds = by_hand.bounds();
        place(
            &mut mirrored,
            "s",
            Some("m1"),
            vec![Polyline::new(outline, true)],
            Transform::IDENTITY,
            Some((bounds.min.z, bounds.max.z)),
        );
        let top_mm = bounds.max.z;
        let near = |a: &Toolpath, b: &Toolpath, case: &str| {
            // A Waterline's rings are joined where each happens to
            // start, which is the mesh's own order: its rings are
            // compared, the moves that keep their height, and not their joins.
            let rings = case.starts_with("Waterline");
            let level =
                |(from, to, _): &(Point3, Point3, f64)| !rings || (from.z - to.z).abs() < 0.01;
            let segments: Vec<_> = cuts(b).into_iter().filter(level).collect();
            let points = cuts(a)
                .into_iter()
                .filter(level)
                .flat_map(|(from, to, _)| [from, to]);
            for p in points {
                // A ring a hair under the model's very top is nearly
                // a point, and where it is found to a millionth of a
                // millimetre in height is anywhere on the crown.
                if p.z > top_mm - 0.1 {
                    continue;
                }
                let nearest_mm = segments
                    .iter()
                    .map(|(from, to, _)| {
                        let (dx, dy, dz) = (to.x - from.x, to.y - from.y, to.z - from.z);
                        let length_sq = dx * dx + dy * dy + dz * dz;
                        let t = if length_sq > 0.0 {
                            (((p.x - from.x) * dx + (p.y - from.y) * dy + (p.z - from.z) * dz)
                                / length_sq)
                                .clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        ((p.x - from.x - t * dx).powi(2)
                            + (p.y - from.y - t * dy).powi(2)
                            + (p.z - from.z - t * dz).powi(2))
                        .sqrt()
                    })
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    nearest_mm <= 0.05,
                    "{case}: {p:?} is {nearest_mm} mm from the other's path"
                );
            }
        };
        let rough = rough_to_edge(0.5);
        let on_bottom = sided.rough(Face::Bottom, &rough);
        let (by_hand_path, _) = generate_surface_rough(&mirrored, &rough).unwrap();
        assert!(on_bottom.toolpath.moves.len() > 100);
        near(
            &on_bottom.toolpath,
            &by_hand_path,
            &format!("rough {flip:?}"),
        );
        near(
            &by_hand_path,
            &on_bottom.toolpath,
            &format!("rough {flip:?}"),
        );
        for strategy in [
            FinishStrategy::Parallel,
            FinishStrategy::Waterline,
            FinishStrategy::ConstantScallop,
        ] {
            let finish = SurfaceFinishOp {
                strategy,
                step_down_mm: Some(1.0),
                angle_deg: if strategy == FinishStrategy::Parallel {
                    30.0
                } else {
                    0.0
                },
                ..to_edge("t2", 0.4, 0.5)
            };
            let case = format!("{strategy:?} {flip:?}");
            let on_bottom = sided.finish(Face::Bottom, None, &finish);
            let (by_hand_path, _) = generate_surface_finish(&mirrored, &finish).unwrap();
            assert!(on_bottom.toolpath.moves.len() > 100, "{case}");
            near(&on_bottom.toolpath, &by_hand_path, &case);
            near(&by_hand_path, &on_bottom.toolpath, &case);
        }
    }
}

/// How far a rough's flat cutter of `radius_mm` is found under
/// `ground_mm` along `toolpath`, and where: the cutter's flat end, its
/// rim drawn in by 0.002 mm as [`probes`] draws it, put down every
/// 0.15 mm along every cutting move, an arc along its curve
/// (`rough::tests::cutter_positions`), and measured on 12 rings of 48
/// points. Over a point, everything of a cutter from its end up is
/// cutter, so the end under the ground is the cutter in what stands
/// there.
fn flat_under(
    toolpath: &Toolpath,
    radius_mm: f64,
    ground_mm: &dyn Fn(Point) -> f64,
) -> crate::surface::parallel::tests::Swept {
    let reach_mm = radius_mm - crate::surface::parallel::tests::RIM_SLACK_MM;
    let mut found = crate::surface::parallel::tests::Swept {
        deepest_mm: 0.0,
        at: Point3::default(),
        nearest_mm: f64::INFINITY,
    };
    for at in crate::surface::rough::tests::cutter_positions(toolpath)
        .into_iter()
        .step_by(3)
    {
        let mut clear_mm = at.z - ground_mm(at.xy());
        for ring in 1..=12 {
            let d_mm = reach_mm * f64::from(ring) / 12.0;
            for spoke in 0..48 {
                let a = f64::from(spoke) * std::f64::consts::TAU / 48.0;
                let q = Point::new(at.x + d_mm * a.cos(), at.y + d_mm * a.sin());
                clear_mm = clear_mm.min(at.z - ground_mm(q));
            }
        }
        found.nearest_mm = found.nearest_mm.min(clear_mm);
        if -clear_mm > found.deepest_mm {
            found.deepest_mm = -clear_mm;
            found.at = at;
        }
    }
    found
}

/// S24 for a rough from below, and its levels (the shadow of the
/// levels above, `shadow.rs` and the rough's own). On all three shapes
/// and both flips (the spoon turned over front to back at 0 past
/// only) a rough of the bottom, and of the top, never has its
/// flat cutter in the exact solid as that side sees it, though below
/// the edge line the model recedes under itself; no level is under the
/// view's floor; outside the outline no cutting point is lower than the
/// edge line less *Past the edge line*; and the rough does clear the
/// ring round the model, to within a step-down of where it stops.
#[test]
fn a_rough_from_below_never_cuts_the_model() {
    let mut failed = Vec::new();
    for flip in FLIPS {
        for sided in three(flip) {
            for past_edge_mm in [0.0, 1.5] {
                for face in FACES {
                    let case = format!(
                        "{} on the {} side, {flip:?}, {past_edge_mm} past",
                        sided.name,
                        face.as_str()
                    );
                    // The spoon, the largest, turned over front to back
                    // at 0 past only (slice 28 left that flip unrun).
                    if sided.name == "spoon" && flip == Flip::FrontToBack && past_edge_mm != 0.0 {
                        continue;
                    }
                    let op = rough_to_edge(past_edge_mm);
                    let cut = sided.rough(face, &op);
                    assert!(!cut.toolpath.moves.is_empty(), "{case}");
                    let model = |q: Point| sided.seen_mm(face, q).unwrap_or(0.0);
                    let found = flat_under(&cut.toolpath, cut.surface.tip().radius_mm(), &model);
                    if found.deepest_mm > never_under_mm(sided.name) {
                        failed.push(format!(
                            "{case}: {:.7} mm into the model at {:?}",
                            found.deepest_mm, found.at
                        ));
                    }
                    let Some(Operation::SurfaceRough(in_view)) = cut.view.operations.first() else {
                        panic!("the view has its rough");
                    };
                    for area in surface_rough_areas(&cut.view, in_view).unwrap() {
                        assert!(
                            area.z_mm >= cut.surface.floor_z_mm() - 1e-9,
                            "{case}: a level at {}",
                            area.z_mm
                        );
                    }
                    let (mut least_mm, mut reached_mm) = (f64::INFINITY, f64::INFINITY);
                    for p in cut_points(&cut.toolpath) {
                        if sided.beyond_seen_mm(face, p.xy()) <= 0.01 {
                            continue;
                        }
                        let over_mm = p.z - (sided.edge_seen_mm(face, p.xy()) - past_edge_mm);
                        least_mm = least_mm.min(over_mm);
                        if sided.beyond_seen_mm(face, p.xy()) > 1.0 {
                            reached_mm = reached_mm.min(over_mm);
                        }
                    }
                    eprintln!(
                        "ROUGH {case}: deepest {:.7}; beside the model from {least_mm:.4} above where it stops, down to {reached_mm:.4}",
                        found.deepest_mm
                    );
                    if least_mm < -edge_read_mm(sided.name) {
                        failed.push(format!("{case}: {:.4} mm past where it stops", -least_mm));
                    }
                    // The end mill steps down 2 mm; the spoon's line
                    // climbs, so a level reaches it only in places.
                    if reached_mm > 2.0 + 1e-6 {
                        failed.push(format!(
                            "{case}: the ring stops {reached_mm:.4} mm above the line"
                        ));
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Material kept (`kept.rs`) is kept on a side view as on any project:
/// the shapes of a boundary are the project's, turned with it. A
/// finish of the lens inside a rectangle and out of a smaller one,
/// drawn in project space, cut from the bottom: every cutter location,
/// turned back into project space, has the cutter's centre inside the
/// one and its radius clear of the other, as from the top.
#[test]
fn a_boundarys_shapes_are_kept_from_below_where_they_are_drawn() {
    for flip in FLIPS {
        let mut sided = lens(flip);
        add_rect(&mut sided.project, "w", 8.0, 6.0, 40.0, 36.0);
        add_rect(&mut sided.project, "k", 36.0, 8.0, 9.0, 7.0);
        let op = SurfaceFinishOp {
            boundary: inside(&["w"], &["k"]),
            step_over_fraction: Some(0.4),
            ..finish_of(&["s"], "t2")
        };
        for face in FACES {
            let cut = sided.finish(face, None, &op);
            let mut cutting = 0;
            for at in cut_points(&cut.toolpath) {
                let p = sided.in_project(face, at.xy());
                cutting += 1;
                assert!(
                    beyond_rect(p, (8.0, 6.0, 48.0, 42.0)) <= 1e-3,
                    "{flip:?}, the {} side: {p:?} is outside the boundary",
                    face.as_str()
                );
                assert!(
                    beyond_rect(p, (36.0, 8.0, 45.0, 15.0)) >= 1.5875 - 2e-3,
                    "{flip:?}, the {} side: {p:?} is in what is kept",
                    face.as_str()
                );
            }
            assert!(cutting > 500, "{cutting} cutting points");
        }
    }
}

/// How far `p` is outside the rectangle from (`x0`, `y0`) to (`x1`,
/// `y1`); below 0 inside.
fn beyond_rect(p: Point, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> f64 {
    let dx = (x0 - p.x).max(p.x - x1);
    let dy = (y0 - p.y).max(p.y - y1);
    if dx > 0.0 && dy > 0.0 {
        dx.hypot(dy)
    } else {
        dx.max(dy)
    }
}

/// `surface_frees_model` (`held.rs`) on a side view says what it says
/// of a one-sided project: whether this side's cut, by itself, goes
/// through the stock as it lies. (Whether the two sides together free
/// the part is the never-loose check's, slice 30.)
///
/// - The ball in its block, to its edge line from either side, with
///   nothing past it: the cut stops 13 mm above the bed, and nothing is
///   said.
/// - A cube whose top is the stock's top stands on the bed once the
///   stock is turned over: *Around the model, down to its base* from
///   the bottom cuts round it to the bed, and says so; from the top it
///   stops at the cube's own bottom, 8 mm up, and says nothing.
/// - That cube to its edge line from the bottom, 10 mm past it: its wall
///   crosses the middle of the stock, so its edge line is there, 10 mm
///   above the bed from either face (the band rule of 2026-12-07), and
///   10 mm past it the cut is at the bed all round, and it is said. From
///   the top the cut stops at the cube's bottom, and says nothing.
#[test]
fn a_side_view_says_what_its_own_cut_frees() {
    let freed = |warnings: &[Warning]| {
        warnings
            .iter()
            .filter(|w| w.code() == WarningCode::SurfaceFreesModel)
            .count()
    };
    for flip in FLIPS {
        let ball = ball(flip);
        for face in FACES {
            let rough = ball.rough(face, &rough_to_edge(0.0));
            let finish = ball.finish(face, None, &to_edge("t2", 0.4, 0.0));
            assert_eq!(freed(&rough.warnings), 0, "{:?}", rough.warnings);
            assert_eq!(freed(&finish.warnings), 0, "{:?}", finish.warnings);
        }

        let mut high = stood(shapes::cube(SLAB_MM), SLAB_AT, 8.0, 20.0);
        high.project.stock.sides = Sides::Two { flip };
        let said = |face: Face, boundary: Boundary, past_edge_mm: f64| {
            let op = SurfaceFinishOp {
                boundary,
                step_over_fraction: Some(0.4),
                past_edge_mm,
                ..finish_of(&["s"], "t2")
            };
            let mut project = high.project.clone();
            project.operations = vec![Operation::SurfaceFinish(op).with_face(face)];
            let view = project.on_side(face).unwrap();
            let Some(Operation::SurfaceFinish(op)) = view.operations.first() else {
                panic!("the view has its finish");
            };
            freed(&generate_surface_finish(&view, op).unwrap().1)
        };
        assert_eq!(
            said(Face::Bottom, Boundary::AroundModel, 0.0),
            1,
            "{flip:?}"
        );
        assert_eq!(said(Face::Top, Boundary::AroundModel, 0.0), 0, "{flip:?}");
        assert_eq!(
            said(Face::Bottom, Boundary::ToModelEdge, 0.0),
            0,
            "{flip:?}"
        );
        assert_eq!(
            said(Face::Bottom, Boundary::ToModelEdge, 10.0),
            1,
            "{flip:?}"
        );
        assert_eq!(
            said(Face::Bottom, Boundary::ToModelEdge, 9.0),
            0,
            "{flip:?}"
        );
        assert_eq!(said(Face::Top, Boundary::ToModelEdge, 10.0), 0, "{flip:?}");
    }
}

/// The other boundaries in a two-sided project are what they are with
/// one side, from either face: they read no edge line and no *Past the
/// edge line*. *Around the model, down to its base* cuts the ring round
/// the lens below its edge line, towards the model's lowest point as
/// that side sees it (3 mm above the bed from either side), as far as
/// the ball nose fits beside the model's edge; *The whole stock* and
/// *Inside shapes* cut to that floor over their own areas. So with
/// these the two sides overlap by all of the model's height, and what
/// holds the part is not theirs to say: it is the never-loose check's
/// (slice 30).
#[test]
fn the_other_boundaries_cut_to_the_floor_from_either_side() {
    for flip in FLIPS {
        let mut sided = lens(flip);
        add_rect(&mut sided.project, "w", 8.0, 4.0, 46.0, 40.0);
        for (boundary, to_the_floor) in [
            (Boundary::AroundModel, false),
            (Boundary::WholeStock, true),
            (inside(&["w"], &[]), true),
        ] {
            for face in FACES {
                let case = format!("{boundary:?} from the {}, {flip:?}", face.as_str());
                let op = SurfaceFinishOp {
                    boundary: boundary.clone(),
                    step_over_fraction: Some(0.4),
                    ..finish_of(&["s"], "t2")
                };
                let cut = sided.finish(face, None, &op);
                assert!((cut.surface.floor_z_mm() - 3.0).abs() <= 1e-9, "{case}");
                assert_eq!(cut.surface.edge_at(Point::new(2.0, 2.0)), None, "{case}");
                let beyond = |q: Point| sided.beyond_seen_mm(face, q);
                let edge_mm = sided.edge_seen_mm(face, Point::new(2.0, 2.0));
                let lowest = lowest_outside(&cut.toolpath, &beyond, 0.5)
                    .unwrap_or_else(|| panic!("{case}: nothing beside the lens"));
                assert!(lowest >= 3.0 - 1e-9, "{case}: {lowest}");
                assert!(
                    lowest <= edge_mm - 0.5,
                    "{case}: stops at {lowest}, the edge line is at {edge_mm}"
                );
                if to_the_floor {
                    let far = lowest_outside(&cut.toolpath, &beyond, 2.0).unwrap();
                    assert!((far - 3.0).abs() <= 1e-6, "{case}: {far}");
                }
                let model = |q: Point| sided.seen_mm(face, q).unwrap_or(3.0);
                let found = swept(&cut.toolpath, cut.surface.tip(), &model);
                assert!(found.deepest_mm <= NEVER_UNDER_MM, "{case}: {found:?}");
            }
        }
    }
}

/// Slice 28's unverified fin, with a flat end mill: the ball, whose
/// edge is upright at its equator, finished on each side by a Waterline
/// with the 6.35 mm end mill `t1`, 0.5 mm a level, *Past the edge
/// line* 0, both flips. A flat cutter's corner reaches the foot of the
/// wall it is beside, so the ball nose's fillet (its tip's radius, up to
/// 0.76 mm between the sides) is not left: between the two sides, in
/// the ring from half a millimetre outside the outline to a cutter's
/// radius, cut into two heightfields with the end mill's true shape,
/// what stands is within twice the edge line's reading, and the two
/// cuts never overlap by more than that. Measured: 0.0000 mm both ways
/// over 3204 cells, both flips: the two flat floors meet at the line.
#[test]
fn a_flat_end_mill_leaves_no_fin_at_an_upright_edge() {
    const FLAT_RADIUS_MM: f64 = 3.175;
    for flip in FLIPS {
        let sided = ball(flip);
        let read_mm = edge_read_mm(sided.name);
        let op = SurfaceFinishOp {
            strategy: FinishStrategy::Waterline,
            step_down_mm: Some(0.5),
            adaptive: true,
            ..to_edge("t1", 0.4, 0.0)
        };
        let (top, bottom) = (
            sided.finish(Face::Top, None, &op),
            sided.finish(Face::Bottom, None, &op),
        );
        let web = web_of(
            &sided,
            &top,
            &bottom,
            FLAT_RADIUS_MM,
            Cutter::Flat {
                radius_mm: FLAT_RADIUS_MM,
            },
        );
        eprintln!(
            "FIN flat, ball {flip:?}: at 0 the web is {:.4} to {:.4} mm over {} cells",
            web.least_mm, web.most_mm, web.cells
        );
        assert!(web.cells > 300, "{flip:?}: {} cells", web.cells);
        assert!(
            web.least_mm >= -2.0 * read_mm,
            "{flip:?}: the sides overlap by {} mm at 0",
            -web.least_mm
        );
        assert!(
            web.most_mm <= 2.0 * read_mm,
            "{flip:?}: a fin of {} mm at 0 with a flat end mill",
            web.most_mm
        );
    }
}

/// What is still refused, by its typed error. A surface operation that
/// says it is on the bottom was taken from the project as drawn and not
/// from its side's view, where every operation is on the top: cut so,
/// it would be the bottom's cut in the top face
/// (`CamError::NotASideView`), with one side or two. (A model's tabs
/// are no longer a refusal: `surface::tests::tabs` holds how each side
/// leaves them, and what of a tab is refused.)
#[test]
fn what_a_surface_generator_still_refuses() {
    use crate::CamError;
    let sided = ball(Flip::LeftToRight);
    let mut one_sided = sided.project.clone();
    one_sided.stock.sides = Sides::One;
    for project in [&sided.project, &one_sided] {
        let rough = SurfaceRoughOp {
            face: Face::Bottom,
            ..rough_to_edge(0.0)
        };
        let finish = SurfaceFinishOp {
            face: Face::Bottom,
            ..to_edge("t2", 0.4, 0.0)
        };
        assert!(matches!(
            generate_surface_rough(project, &rough),
            Err(CamError::NotASideView { op }) if op == rough.id
        ));
        assert!(matches!(
            generate_surface_finish(project, &finish),
            Err(CamError::NotASideView { op }) if op == finish.id
        ));
    }
}

/// *Past the edge line* that is not a number is refused where it is
/// read, by name: read as it stands it would be no stop at all. Where
/// it is not read (one side, another boundary) it refuses nothing.
#[test]
fn a_past_the_edge_line_that_is_no_number_is_refused() {
    use crate::CamError;
    let sided = ball(Flip::LeftToRight);
    for past_edge_mm in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let finish = to_edge("t2", 0.4, past_edge_mm);
        assert!(matches!(
            generate_surface_finish(&sided.project, &finish),
            Err(CamError::SurfacePastEdge { op, .. }) if op == finish.id
        ));
        let rough = rough_to_edge(past_edge_mm);
        assert!(matches!(
            generate_surface_rough(&sided.project, &rough),
            Err(CamError::SurfacePastEdge { op, .. }) if op == rough.id
        ));
        let mut one_sided = sided.project.clone();
        one_sided.stock.sides = Sides::One;
        assert!(generate_surface_rough(&one_sided, &rough).is_ok());
        let around = SurfaceRoughOp {
            boundary: Boundary::AroundModel,
            ..rough
        };
        assert!(generate_surface_rough(&sided.project, &around).is_ok());
    }
}
