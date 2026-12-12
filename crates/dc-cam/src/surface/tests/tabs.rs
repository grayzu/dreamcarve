// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's tabs in the surface (`docs/specs/phase-7/two-sided.md`,
//! capability 163, acceptance 200, S23 and S29;
//! `docs/specs/phase-7/two-sided-design.md`, "Model tabs" and "Test plan
//! → Model tabs (slice 29)").
//!
//! A tab is what holds a two-sided part in its stock once both sides
//! are cut, so every claim here is made against a body worked out in
//! this file, from the shape's own outline and the closed form of its
//! edge line, in project space, and never from the code that cuts:
//!
//! - the tab's **stretch** is the outline within half its width, along
//!   the outline, of the point nearest the tab's point;
//! - in plan the body is a **bar** as wide as the tab, centred on the
//!   middle of the stretch's chord and square to it, running outward,
//!   less what is inside the outline;
//! - in height it is half its thickness either side of the edge line
//!   at the tab's middle.
//!
//! A side's toolpath is in that side's view: a point `q` of the bottom
//! view is the project's `Turn::point(q)` and a height `z` there is
//! the project's `T − z` (`sides.rs`), so "the same tab from both
//! sides" is said by mapping each side's moves back to project space.
//! What the two sides leave is measured in two heightfields cut with
//! the cutters' own shapes (`crate::heightfield`, which reads no
//! `Surface` and no `HeightGrid`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::sides::{
    BALL_NOSE, CutOn, FACES, FLIPS, Sided, ball, cut_points, edge_read_mm, lens, never_under_mm,
    ridge_mm, rough_to_edge, spoon, to_edge,
};
use crate::heightfield::{Cutter, Heightfield, chords};
use crate::run::{RunLabel, ToolRun};
use crate::surface::Surface;
use crate::surface::parallel::tests::{FOUR_TOOLS, probes, swept};
use crate::toolpath::Toolpath;
use crate::{generate_surface_finish, generate_surface_rough};
use dc_geometry::{Point, Point3, Rect};
use dc_project::{
    Board, Boundary, Cleanup, Face, FinishStrategy, Flip, InstanceId, ModelTab, Operation, Project,
    Sides, SurfaceFinishOp, SurfaceRoughOp, TabId, ToolId, validate,
};
use std::time::Instant;

/// How far inside a body's sides a point is taken to be in it, mm: the
/// thousandth of a millimetre an outline's booleans keep, a model's
/// single precision, and the rim a cutter's probes are pulled in by.
const SIDE_MM: f64 = 0.005;

/// How closely a move is walked, mm.
const WALK_MM: f64 = 0.2;

/// The ball nose `t2`'s radius and the end mill `t1`'s, mm.
const BALL_MM: f64 = 1.5875;
const FLAT_MM: f64 = 3.175;

/// A closed polygon measured along itself.
struct Ring {
    points: Vec<Point>,
    /// How far along each corner is, and the whole length last.
    along_mm: Vec<f64>,
}

impl Ring {
    fn of(points: Vec<Point>) -> Self {
        let mut along_mm = vec![0.0];
        for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
            along_mm.push(along_mm.last().unwrap() + a.distance_to(*b));
        }
        Self { points, along_mm }
    }

    fn length_mm(&self) -> f64 {
        *self.along_mm.last().unwrap()
    }

    /// The point `along_mm` round the ring, past its start as often as
    /// that is.
    fn at(&self, along_mm: f64) -> Point {
        let s = along_mm.rem_euclid(self.length_mm());
        let n = self.points.len();
        let k = self
            .along_mm
            .partition_point(|start| *start <= s)
            .clamp(1, n)
            - 1;
        let (a, b) = (self.points[k], self.points[(k + 1) % n]);
        let side_mm = self.along_mm[k + 1] - self.along_mm[k];
        let t = if side_mm > 0.0 {
            (s - self.along_mm[k]) / side_mm
        } else {
            0.0
        };
        Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
    }

    /// How far along the ring its point nearest `p` is.
    fn nearest_mm(&self, p: Point) -> f64 {
        let n = self.points.len();
        let (mut best_mm, mut at_mm) = (f64::INFINITY, 0.0);
        for k in 0..n {
            let (a, b) = (self.points[k], self.points[(k + 1) % n]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let length_sq = dx * dx + dy * dy;
            let t = if length_sq > 0.0 {
                (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d_mm = (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy);
            if d_mm < best_mm {
                best_mm = d_mm;
                at_mm = self.along_mm[k] + t * length_sq.sqrt();
            }
        }
        at_mm
    }
}

/// A tab's body as this file works it out, in project space.
#[derive(Debug, Clone)]
struct Bar {
    /// The middle of the stretch's chord.
    origin: Point,
    /// Outward, square to the chord.
    out: (f64, f64),
    width_mm: f64,
    /// How far behind the chord the stretch reaches.
    back_mm: f64,
    /// The edge line there, by the shape's closed form.
    edge_mm: f64,
    thickness_mm: f64,
}

impl Bar {
    /// Outward of the chord and across from the bar's middle line.
    fn offsets_mm(&self, p: Point) -> (f64, f64) {
        let (dx, dy) = (p.x - self.origin.x, p.y - self.origin.y);
        (
            dx * self.out.0 + dy * self.out.1,
            dx * self.out.1 - dy * self.out.0,
        )
    }

    /// The point `outward_mm` out of the chord and `across_mm` across.
    fn point(&self, outward_mm: f64, across_mm: f64) -> Point {
        Point::new(
            self.origin.x + outward_mm * self.out.0 + across_mm * self.out.1,
            self.origin.y + outward_mm * self.out.1 - across_mm * self.out.0,
        )
    }

    /// True when `p` is in the bar narrowed by `by_mm` a side (widened,
    /// below 0).
    fn holds(&self, p: Point, by_mm: f64) -> bool {
        let (outward_mm, across_mm) = self.offsets_mm(p);
        outward_mm >= -self.back_mm && across_mm.abs() <= self.width_mm / 2.0 - by_mm
    }

    /// How far `p` is from the bar, mm.
    fn distance_mm(&self, p: Point) -> f64 {
        let (outward_mm, across_mm) = self.offsets_mm(p);
        (-self.back_mm - outward_mm)
            .max(0.0)
            .hypot((across_mm.abs() - self.width_mm / 2.0).max(0.0))
    }
}

/// A shape in its stock with tabs on its outline.
pub(super) struct Tabbed {
    pub(super) sided: Sided,
    bars: Vec<Bar>,
}

impl Tabbed {
    /// `sided` with a tab `width_mm` wide and `thickness_mm` thick at
    /// each of `places`, fractions of the way round its outline. Each
    /// tab's point is given a little off the outline: a tab stands at
    /// the point of the outline nearest its point.
    pub(super) fn new(mut sided: Sided, places: &[f64], width_mm: f64, thickness_mm: f64) -> Self {
        let ring = Ring::of(sided.shape.outline());
        let mut bars = Vec::new();
        for (index, place) in places.iter().enumerate() {
            let on = ring.at(place * ring.length_mm());
            let given = Point::new(on.x + 0.11, on.y - 0.07);
            sided.project.model_tabs.push(ModelTab {
                id: TabId::new(format!("tab{}", index + 1)),
                instance: InstanceId::new("s"),
                profile: 0,
                x_mm: given.x,
                y_mm: given.y,
                width_mm,
                thickness_mm,
                shape: dc_project::TabShape::Rect,
            });
            let at_mm = ring.nearest_mm(given);
            let placed = |p: Point| Point::new(p.x + sided.at.x, p.y + sided.at.y);
            let (from, to, middle) = (
                placed(ring.at(at_mm - width_mm / 2.0)),
                placed(ring.at(at_mm + width_mm / 2.0)),
                placed(ring.at(at_mm)),
            );
            let chord_mm = from.distance_to(to);
            // The outline is counter-clockwise: the outside is on the
            // right of the way it runs.
            let out = ((to.y - from.y) / chord_mm, -(to.x - from.x) / chord_mm);
            let origin = Point::new(f64::midpoint(from.x, to.x), f64::midpoint(from.y, to.y));
            let mut bar = Bar {
                origin,
                out,
                width_mm,
                back_mm: 0.0,
                edge_mm: sided.edge_mm(middle),
                thickness_mm,
            };
            for k in 0..=40 {
                let s = at_mm - width_mm / 2.0 + width_mm * f64::from(k) / 40.0;
                let (outward_mm, _) = bar.offsets_mm(placed(ring.at(s)));
                bar.back_mm = bar.back_mm.max(-outward_mm);
            }
            // Outward is away from the model.
            assert!(
                sided.beyond_mm(bar.point(1.0, 0.0)) > 0.0,
                "{}: tab {index} points into the model",
                sided.name
            );
            bars.push(bar);
        }
        assert_eq!(errors(&sided.project), [""; 0], "{}", sided.name);
        Self { sided, bars }
    }

    /// True when the project's point `p` is in tab `bar`'s body seen
    /// from above, narrowed by `by_mm`.
    fn in_body(&self, bar: &Bar, p: Point, by_mm: f64) -> bool {
        bar.holds(p, by_mm) && self.sided.beyond_mm(p) > by_mm
    }

    /// The top of `bar`'s body as `face`'s view sees it, mm above that
    /// view's bed: half the thickness above the edge line from the top,
    /// and the same below it turned up from the bottom.
    fn top_seen_mm(&self, bar: &Bar, face: Face) -> f64 {
        let edge_mm = match face {
            Face::Top => bar.edge_mm,
            Face::Bottom => self.sided.thickness_mm - bar.edge_mm,
        };
        (edge_mm + bar.thickness_mm / 2.0).min(self.sided.thickness_mm)
    }

    /// How far every bar is from the project's point `p`, at least.
    fn off_bars_mm(&self, p: Point) -> f64 {
        self.bars
            .iter()
            .map(|bar| bar.distance_mm(p))
            .fold(f64::INFINITY, f64::min)
    }
}

/// The codes of validation's errors on `project`.
fn errors(project: &Project) -> Vec<&'static str> {
    validate(project)
        .iter()
        .filter(|p| p.is_error())
        .map(|p| p.code())
        .collect()
}

/// The lens with three tabs 5 mm wide and 4 mm thick, about its edge
/// line at 6 mm: from 4 to 8 mm of a stock 15 mm thick.
pub(super) fn tabbed_lens(flip: Flip) -> Tabbed {
    Tabbed::new(lens(flip), &[0.06, 0.39, 0.71], 5.0, 4.0)
}

/// Acceptance 200's ball in its block with four tabs 6 mm wide and
/// 6 mm thick, about its equator: from 10 to 16 mm.
pub(super) fn tabbed_ball(flip: Flip) -> Tabbed {
    Tabbed::new(ball(flip), &[0.03, 0.28, 0.53, 0.78], 6.0, 6.0)
}

/// How far behind its chord a stretch `width_mm` long, with its middle
/// `at_mm` round `ring`, reaches, mm: above 0 where the outline bends
/// inward, so that the model is hollow there seen from outside.
fn inward_mm(ring: &Ring, at_mm: f64, width_mm: f64) -> f64 {
    let (from, to) = (
        ring.at(at_mm - width_mm / 2.0),
        ring.at(at_mm + width_mm / 2.0),
    );
    let chord_mm = from.distance_to(to);
    let out = ((to.y - from.y) / chord_mm, -(to.x - from.x) / chord_mm);
    (0..=40)
        .map(|k| ring.at(at_mm - width_mm / 2.0 + width_mm * f64::from(k) / 40.0))
        .map(|p| -((p.x - from.x) * out.0 + (p.y - from.y) * out.1))
        .fold(0.0, f64::max)
}

/// The two-sided spoon with four tabs 8 mm wide and 5 mm thick: three
/// round its bowl and its handle, and one at its neck, where its
/// outline bends inward most. There the points whose nearest point of
/// the outline is on the tab's stretch narrow as they go outward, and a
/// tab must not: its body is a bar, as wide out at the stock as at the
/// model.
pub(super) fn tabbed_spoon(flip: Flip) -> Tabbed {
    const WIDTH_MM: f64 = 8.0;
    let sided = spoon(flip);
    let ring = Ring::of(sided.shape.outline());
    let (hollow_mm, neck) = (0..600)
        .map(|k| f64::from(k) / 600.0)
        .map(|place| (inward_mm(&ring, place * ring.length_mm(), WIDTH_MM), place))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap();
    assert!(
        hollow_mm > 0.05,
        "the spoon's neck bends inward by {hollow_mm} mm over a tab"
    );
    let tabbed = Tabbed::new(sided, &[0.08, 0.33, 0.52, neck], WIDTH_MM, 5.0);
    assert!(
        tabbed.bars[3].back_mm > 0.05,
        "the tab at the neck, {neck} of the way round: {:?}",
        tabbed.bars[3]
    );
    tabbed
}

/// Where a cutter is put down along `toolpath`: both ends of each
/// cutting move, an arc as its chords, and every [`WALK_MM`] between.
fn walked(toolpath: &Toolpath) -> Vec<Point3> {
    let mut out = Vec::new();
    for pair in toolpath.moves.windows(2) {
        if !pair[1].is_cut() {
            continue;
        }
        for (a, b) in chords(pair[0].to, &pair[1]) {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a count of steps"
            )]
            let steps = (a.xy().distance_to(b.xy()) / WALK_MM).ceil().max(1.0) as u32;
            for k in 0..=steps {
                let t = f64::from(k) / f64::from(steps);
                out.push(Point3::new(
                    a.x + (b.x - a.x) * t,
                    a.y + (b.y - a.y) * t,
                    a.z + (b.z - a.z) * t,
                ));
            }
        }
    }
    out
}

/// What a side's toolpath does at the tabs.
#[derive(Debug, Clone, Copy)]
struct AtTabs {
    /// The most any point of the cutter is under a tab's top inside its
    /// body, mm, and where the tip was.
    deepest_mm: f64,
    at: Point3,
    /// Cutter locations whose cutter reaches over a body.
    over: usize,
    /// Cutter locations beside a body: outside the outline, within the
    /// cutter's diameter and a millimetre of a bar, and half a
    /// millimetre or more under its top.
    beside: usize,
}

/// S23 on a tab: the cutter of `cut`, with its true shape, put down all
/// along the toolpath, against every tab's body.
fn at_tabs(tabbed: &Tabbed, face: Face, cut: &CutOn) -> AtTabs {
    let tip = cut.surface.tip();
    let probes = probes(tip);
    let mut found = AtTabs {
        deepest_mm: 0.0,
        at: Point3::default(),
        over: 0,
        beside: 0,
    };
    for at in walked(&cut.toolpath) {
        let p = tabbed.sided.in_project(face, at.xy());
        for bar in &tabbed.bars {
            let off_mm = bar.distance_mm(p);
            let top_mm = tabbed.top_seen_mm(bar, face);
            if off_mm <= 2.0 * tip.radius_mm() + 1.0
                && at.z < top_mm - 0.5
                && tabbed.sided.beyond_mm(p) > 0.0
            {
                found.beside += 1;
            }
            if off_mm > tip.radius_mm() {
                continue;
            }
            let mut reaches = false;
            for &(dx, dy, under_mm) in &probes {
                let q = tabbed
                    .sided
                    .in_project(face, Point::new(at.x + dx, at.y + dy));
                if !tabbed.in_body(bar, q, SIDE_MM) {
                    continue;
                }
                reaches = true;
                let under_top_mm = top_mm - (at.z + under_mm);
                if under_top_mm > found.deepest_mm {
                    found.deepest_mm = under_top_mm;
                    found.at = at;
                }
            }
            if reaches {
                found.over += 1;
            }
        }
    }
    found
}

/// The finish strategies, each with the ball nose `t2` to the model's
/// edge, `past_edge_mm` past the edge line.
fn strategies(past_edge_mm: f64) -> Vec<(&'static str, SurfaceFinishOp)> {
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
            "slope range",
            SurfaceFinishOp {
                slope_min_deg: Some(0.0),
                slope_max_deg: Some(40.0),
                ..parallel
            },
        ),
    ]
}

/// The floor each view has over a tab, on the surface every reader
/// makes: one body from both faces. In each body, at its middle line
/// and near both sides, just outside the outline and a millimetre out:
///
/// - the top view's floor is the tab's top, half its thickness above
///   the edge line (within the reading of the line), and the bottom
///   view's, at the same place of the stock, is half its thickness
///   above the line as that view has it;
/// - between the two the body is the thickness asked for, **never
///   less**, and more only by what the line climbs within a stretch of
///   the rim either side of the tab's middle;
/// - a cutter's radius and a little more beside the bar the floor is
///   what it is with no tab at all;
/// - with *Around the model, down to its base*, which reads no edge
///   line for its own cut, the tabs stand at the same heights.
#[test]
fn a_model_tab_is_one_body_from_both_faces() {
    for flip in FLIPS {
        for tabbed in [tabbed_lens(flip), tabbed_ball(flip), tabbed_spoon(flip)] {
            let sided = &tabbed.sided;
            let read_mm = edge_read_mm(sided.name);
            for boundary in [Boundary::ToModelEdge, Boundary::AroundModel] {
                let op = SurfaceFinishOp {
                    boundary: boundary.clone(),
                    ..to_edge("t2", 0.4, 0.0)
                };
                let surface = |face: Face, tabs: bool| {
                    let mut project = sided.project.clone();
                    if !tabs {
                        project.model_tabs.clear();
                    }
                    project.operations = vec![Operation::SurfaceFinish(op.clone()).with_face(face)];
                    let view = project.on_side(face).unwrap();
                    let Some(Operation::SurfaceFinish(op)) = view.operations.first() else {
                        panic!("the view has its finish");
                    };
                    Surface::of_finish(&view, op).unwrap()
                };
                let (top, bottom) = (surface(Face::Top, true), surface(Face::Bottom, true));
                let (bare_top, bare_bottom) =
                    (surface(Face::Top, false), surface(Face::Bottom, false));
                for (index, bar) in tabbed.bars.iter().enumerate() {
                    let case = format!("{} {flip:?} {boundary:?}, tab {index}", sided.name);
                    let half_mm = bar.width_mm / 2.0;
                    let mut asked = 0;
                    for outward_mm in [0.3, 1.0, 2.5] {
                        for across_mm in [0.0, half_mm - 0.1, 0.1 - half_mm] {
                            let p = bar.point(outward_mm, across_mm);
                            if !tabbed.in_body(bar, p, 0.05) {
                                continue;
                            }
                            asked += 1;
                            let q = sided.turn.point(p);
                            let (above_mm, below_mm) = (top.floor_at(p), bottom.floor_at(q));
                            let top_mm = bar.edge_mm + bar.thickness_mm / 2.0;
                            assert!(
                                (above_mm - top_mm).abs() <= read_mm,
                                "{case}: the top view's floor at {p:?} is {above_mm}, the tab's top {top_mm}"
                            );
                            let thick_mm = above_mm + below_mm - sided.thickness_mm;
                            assert!(
                                thick_mm >= bar.thickness_mm - 1e-9
                                    && thick_mm <= bar.thickness_mm + 2.0 * read_mm,
                                "{case}: at {p:?} the two views hold {thick_mm} mm, of {} asked",
                                bar.thickness_mm
                            );
                        }
                    }
                    assert!(asked >= 6, "{case}: {asked} points of the body were asked");
                    // Beside the bar, past the cutter's radius.
                    for across_mm in [half_mm + BALL_MM + 0.05, -half_mm - BALL_MM - 0.05] {
                        let p = bar.point(1.0, across_mm);
                        if sided.beyond_mm(p) < BALL_MM + 0.05 || tabbed.off_bars_mm(p) < BALL_MM {
                            continue;
                        }
                        let q = sided.turn.point(p);
                        assert_eq!(top.floor_at(p), bare_top.floor_at(p), "{case}: beside");
                        assert_eq!(
                            bottom.floor_at(q),
                            bare_bottom.floor_at(q),
                            "{case}: beside, from below"
                        );
                    }
                }
            }
        }
    }
}

/// A tab runs from the model across the whole of the cut round it, and
/// past it: its bar does not end where one operation's cutter does.
/// With *The whole stock* the floor is the tab's top all the way to the
/// stock's edge, and with *To the model's edge*, whose cutter's centre
/// goes a radius outside the outline, it still is three radii out;
/// beside the bar it is not.
#[test]
fn a_tab_runs_past_the_operations_reach() {
    let tabbed = tabbed_ball(Flip::LeftToRight);
    let sided = &tabbed.sided;
    for boundary in [Boundary::WholeStock, Boundary::ToModelEdge] {
        for face in FACES {
            let op = SurfaceFinishOp {
                boundary: boundary.clone(),
                ..to_edge("t2", 0.4, 0.0)
            };
            let view = sided.view(face, &[Operation::SurfaceFinish(op)]);
            let Some(Operation::SurfaceFinish(op)) = view.operations.first() else {
                panic!("the view has its finish");
            };
            let surface = Surface::of_finish(&view, op).unwrap();
            for bar in &tabbed.bars {
                let top_mm = tabbed.top_seen_mm(bar, face);
                let mut out_mm = 0.5;
                let mut asked = 0;
                loop {
                    let p = bar.point(out_mm, 0.0);
                    let on_stock = p.x > 0.5 && p.x < 59.5 && p.y > 0.5 && p.y < 59.5;
                    if !on_stock {
                        break;
                    }
                    let q = match face {
                        Face::Top => p,
                        Face::Bottom => sided.turn.point(p),
                    };
                    // *To the model's edge*: the cutter's centre is a
                    // radius out at most, and its edge a diameter.
                    if boundary == Boundary::ToModelEdge && out_mm > 3.0 * BALL_MM {
                        break;
                    }
                    if sided.beyond_mm(p) > 0.05 {
                        asked += 1;
                        assert!(
                            (surface.floor_at(q) - top_mm).abs() < edge_read_mm("ball"),
                            "{boundary:?}, the {} side: {out_mm} mm out the floor is {}, the tab's top {top_mm}",
                            face.as_str(),
                            surface.floor_at(q)
                        );
                    }
                    out_mm += 0.75;
                }
                let least = if boundary == Boundary::WholeStock {
                    16
                } else {
                    4
                };
                assert!(
                    asked >= least,
                    "{boundary:?}: {asked} points out along the bar"
                );
                // Three diameters beside it, nothing is raised.
                let beside = bar.point(4.0, bar.width_mm / 2.0 + 6.0 * BALL_MM);
                if tabbed.off_bars_mm(beside) > 2.0 * BALL_MM && sided.beyond_mm(beside) > 0.1 {
                    let q = match face {
                        Face::Top => beside,
                        Face::Bottom => sided.turn.point(beside),
                    };
                    assert!(surface.floor_at(q) < top_mm - 1.0, "{boundary:?}: beside");
                }
            }
        }
    }
}

/// One strategy's cut of one side, held to the tabs and to what slice
/// 28 holds of a cut with no tab: nothing of the cutter is in a tab's
/// body, the cutter does come beside the tabs and over them, no cutter
/// location beside the model is past where the side stops, and (when
/// `model` is asked) nothing of the cutter is in the model.
fn held(
    tabbed: &Tabbed,
    case: &str,
    face: Face,
    cut: &CutOn,
    past_edge_mm: Option<f64>,
    model: bool,
    failed: &mut Vec<String>,
) -> AtTabs {
    let sided = &tabbed.sided;
    let read_mm = edge_read_mm(sided.name);
    let found = at_tabs(tabbed, face, cut);
    if found.deepest_mm > read_mm + never_under_mm(sided.name) {
        failed.push(format!(
            "{case}: {:.5} mm into a tab at {:?}",
            found.deepest_mm, found.at
        ));
    }
    if let Some(past_edge_mm) = past_edge_mm {
        for p in cut_points(&cut.toolpath) {
            if sided.beyond_seen_mm(face, p.xy()) <= 0.01 {
                continue;
            }
            let over_mm = p.z - (sided.edge_seen_mm(face, p.xy()) - past_edge_mm);
            if over_mm < -read_mm {
                failed.push(format!(
                    "{case}: {p:?} is {:.4} mm past where it stops",
                    -over_mm
                ));
                break;
            }
        }
    }
    if model {
        let ground = |q: Point| sided.seen_mm(face, q).unwrap_or(0.0);
        let gouge = swept(&cut.toolpath, cut.surface.tip(), &ground);
        if gouge.deepest_mm > never_under_mm(sided.name) {
            failed.push(format!(
                "{case}: {:.7} mm into the model at {:?}",
                gouge.deepest_mm, gouge.at
            ));
        }
    }
    found
}

/// Acceptance 200, S23 on a tab and S29's second half, on the moves.
/// The lens, the ball in its block and the spoon, with three or four
/// tabs each, both flips (the spoon, the largest, turned over left to
/// right), both sides: a rough, each finish strategy (Parallel,
/// Waterline, Constant scallop), a Parallel held to a slope range, and
/// a finish with its cleanup after roughing. For each, the cutter with
/// its true shape is put down every 0.2 mm along every cutting move,
/// brought back to project space, and no point of it is inside any
/// tab's body, by this file's own body, beyond the reading of the edge
/// line. The cutter does go over each case's tabs and down beside them
/// (but an end mill beside the ball, which stands on the ball there,
/// and passes held to a slope range, which are on the tabs' level
/// tops): the check is of moves that are there. And with the tabs in, what
/// slice 28 holds still holds: no cutter location beside the model is
/// past where its side stops, and on the lens and the ball nothing of
/// the cutter is in the model.
///
/// Then the four cutters (flat, ball, V, tapered ball nose) on the
/// ball, with Parallel; and *Around the model, down to its base*, whose
/// cut goes far below a tab on both sides.
#[test]
fn no_move_of_any_strategy_enters_a_tab() {
    let mut failed = Vec::new();
    let started = Instant::now();
    for flip in FLIPS {
        for tabbed in [tabbed_lens(flip), tabbed_ball(flip), tabbed_spoon(flip)] {
            let sided = &tabbed.sided;
            let spoon = sided.name == "spoon";
            if spoon && flip == Flip::FrontToBack {
                continue;
            }
            let rough = rough_to_edge(0.0);
            for face in FACES {
                let side = format!("{} on the {} side, {flip:?}", sided.name, face.as_str());
                // The rough.
                let cut = sided.rough(face, &rough);
                let found = held(
                    &tabbed,
                    &format!("{side}, rough"),
                    face,
                    &cut,
                    Some(0.0),
                    false,
                    &mut failed,
                );
                eprintln!("TABS {side}, rough: {found:?}");
                if found.beside < 20 {
                    failed.push(format!(
                        "{side}, rough: {} locations beside a tab",
                        found.beside
                    ));
                }
                // The strategies.
                for (strategy, op) in strategies(0.5) {
                    // The spoon by Parallel and by a Waterline.
                    if spoon && !matches!(strategy, "parallel" | "waterline") {
                        continue;
                    }
                    let case = format!("{side}, {strategy}");
                    let cut = sided.finish(face, None, &op);
                    let found = held(&tabbed, &case, face, &cut, Some(0.5), !spoon, &mut failed);
                    eprintln!("TABS {case}: {found:?}");
                    // Held to a slope range, the passes are over the
                    // tabs' level tops and not down beside them.
                    let beside = if strategy == "slope range" { 0 } else { 20 };
                    if found.beside < beside || found.over < 20 {
                        failed.push(format!(
                            "{case}: {} locations beside a tab and {} over one",
                            found.beside, found.over
                        ));
                    }
                }
                // The cleanup after roughing, with the end mill.
                if !spoon {
                    let case = format!("{side}, cleanup");
                    let op = SurfaceFinishOp {
                        cleanup: Some(Cleanup {
                            walls: true,
                            floors: true,
                        }),
                        tool: ToolId::new("t1"),
                        ..to_edge("t1", 0.4, 0.0)
                    };
                    let cut = sided.finish(face, Some(&rough), &op);
                    let found = held(&tabbed, &case, face, &cut, Some(0.0), false, &mut failed);
                    eprintln!("TABS {case}: {found:?}");
                    // An end mill beside the ball stands on the ball,
                    // above the tabs: it is over them and not beside.
                    if found.over < 20 {
                        failed.push(format!("{case}: {} locations over a tab", found.over));
                    }
                }
            }
        }
        // The four cutters, and the boundary that reads no edge line.
        let tabbed = tabbed_ball(flip);
        for face in FACES {
            for (name, tool, step_over) in FOUR_TOOLS {
                let case = format!("ball, {name}, the {} side, {flip:?}", face.as_str());
                let cut = tabbed
                    .sided
                    .finish(face, None, &to_edge(tool, step_over, 1.0));
                let found = held(&tabbed, &case, face, &cut, Some(1.0), false, &mut failed);
                eprintln!("TABS {case}: {found:?}");
                let beside = if name == "flat" { 0 } else { 20 };
                if found.beside < beside || found.over < 20 {
                    failed.push(format!(
                        "{case}: {} locations beside a tab and {} over one",
                        found.beside, found.over
                    ));
                }
            }
            let around = SurfaceFinishOp {
                boundary: Boundary::AroundModel,
                ..to_edge("t2", 0.4, 0.0)
            };
            let rough = SurfaceRoughOp {
                boundary: Boundary::AroundModel,
                ..rough_to_edge(0.0)
            };
            let case = format!(
                "ball, around the model, the {} side, {flip:?}",
                face.as_str()
            );
            for (what, cut) in [
                ("finish", tabbed.sided.finish(face, None, &around)),
                ("rough", tabbed.sided.rough(face, &rough)),
            ] {
                let found = held(
                    &tabbed,
                    &format!("{case}, {what}"),
                    face,
                    &cut,
                    None,
                    false,
                    &mut failed,
                );
                eprintln!("TABS {case}, {what}: {found:?}");
                if found.beside < 20 {
                    failed.push(format!(
                        "{case}, {what}: {} locations beside a tab",
                        found.beside
                    ));
                }
            }
        }
    }
    eprintln!("TABS took {:.1} s", started.elapsed().as_secs_f64());
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Slice 29's unverified boundaries: a model's tabs under *The whole
/// stock* and under *Inside shapes* (a drawn rectangle round the ball,
/// well inside the stock), which cut to the floor round the model and
/// read no edge line for their own cut. On the ball in its block, both
/// flips, both sides, a rough and a Parallel finish each: no point of
/// the cutter, put down all along every cutting move with its true
/// shape, is in any tab's body, and the cutter does come down beside
/// the tabs and over them, so the check is of moves that are there.
#[test]
fn tabs_stand_under_the_whole_stock_and_inside_shapes() {
    use crate::surface::parallel::tests::{add_rect, inside};
    let mut failed = Vec::new();
    for flip in FLIPS {
        let mut tabbed = tabbed_ball(flip);
        add_rect(&mut tabbed.sided.project, "w", 6.0, 6.0, 48.0, 48.0);
        for (name, boundary) in [
            ("the whole stock", Boundary::WholeStock),
            ("inside shapes", inside(&["w"], &[])),
        ] {
            for face in FACES {
                let case = format!("ball, {name}, the {} side, {flip:?}", face.as_str());
                let finish = SurfaceFinishOp {
                    boundary: boundary.clone(),
                    ..to_edge("t2", 0.4, 0.0)
                };
                let rough = SurfaceRoughOp {
                    boundary: boundary.clone(),
                    ..rough_to_edge(0.0)
                };
                for (what, cut) in [
                    ("finish", tabbed.sided.finish(face, None, &finish)),
                    ("rough", tabbed.sided.rough(face, &rough)),
                ] {
                    let found = held(
                        &tabbed,
                        &format!("{case}, {what}"),
                        face,
                        &cut,
                        None,
                        false,
                        &mut failed,
                    );
                    eprintln!("TABS {case}, {what}: {found:?}");
                    if found.beside < 20 || found.over < 20 {
                        failed.push(format!(
                            "{case}, {what}: {} locations beside a tab and {} over one",
                            found.beside, found.over
                        ));
                    }
                }
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// What the two sides leave at one tab, from their heightfields.
#[derive(Debug, Clone, Copy)]
struct Left {
    /// The thinnest and the thickest the stock is left anywhere in the
    /// tab's body, mm.
    thinnest_mm: f64,
    thickest_mm: f64,
    cells: usize,
    /// How far across the bar those cells reach, mm: all of them are
    /// that thick.
    across_mm: f64,
    /// How wide the stock is left at the tab's full thickness, across
    /// the bar, at the narrowest of the lines across it that were
    /// measured, mm; and at the widest. No line is measured where the
    /// outline bends inward so far that every line across the bar runs
    /// into the model.
    narrowest_mm: f64,
    widest_mm: f64,
}

/// What is left in the ring round the model away from every tab.
#[derive(Debug, Clone, Copy)]
struct Away {
    most_mm: f64,
    least_mm: f64,
    cells: usize,
}

/// The stock both sides leave, as [`super::sides`]'s `web_of` has it:
/// the top's cut into one heightfield in project space, the bottom's
/// into another in its view, each with its cutter's own shape, and the
/// web between them at each cell, the top field's height plus the
/// bottom field's at the mirrored cell, less the thickness. At each
/// tab: the web over the body, from a cell outside the outline to
/// `reach_mm` outside it (where both sides cut beside the bar), a cell
/// in from the bar's sides; and how wide the stock is left at the
/// tab's thickness across the bar. Away from the tabs (`clear_mm` and
/// more from every bar), the web in the ring to `reach_mm`.
fn left_by(
    tabbed: &Tabbed,
    top: &CutOn,
    bottom: &CutOn,
    cutter: Cutter,
    cell_mm: f64,
    reach_mm: f64,
    clear_mm: f64,
) -> (Vec<Left>, Away) {
    let sided = &tabbed.sided;
    let stock = &sided.project.stock;
    let bounds = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(stock.width_mm, stock.height_mm),
    };
    let field_of = |cut: &CutOn| {
        let mut field = Heightfield::new(bounds, cell_mm, sided.thickness_mm, None);
        let run = ToolRun {
            label: RunLabel::Main,
            tool: ToolId::new("t"),
            toolpath: cut.toolpath.clone(),
            board: Board::Female,
        };
        field.cut_runs(&[run], |_| cutter);
        field
    };
    let (above, below) = (field_of(top), field_of(bottom));
    let (nx, ny) = above.size();
    let mirrored = |i: usize, j: usize| match sided.turn.flip() {
        Flip::LeftToRight => (nx - 1 - i, j),
        Flip::FrontToBack => (i, ny - 1 - j),
    };
    let web_mm = |i: usize, j: usize| {
        let (mi, mj) = mirrored(i, j);
        above.z_mm(i, j) + below.z_mm(mi, mj) - sided.thickness_mm
    };
    let mut lefts: Vec<Left> = tabbed
        .bars
        .iter()
        .map(|_| Left {
            thinnest_mm: f64::INFINITY,
            thickest_mm: f64::NEG_INFINITY,
            cells: 0,
            across_mm: 0.0,
            narrowest_mm: f64::INFINITY,
            widest_mm: 0.0,
        })
        .collect();
    let mut sides = vec![(f64::INFINITY, f64::NEG_INFINITY); tabbed.bars.len()];
    let mut away = Away {
        most_mm: f64::NEG_INFINITY,
        least_mm: f64::INFINITY,
        cells: 0,
    };
    for j in 0..ny {
        for i in 0..nx {
            let p = above.cell(i, j);
            let (mi, mj) = mirrored(i, j);
            // The stock's sides are whole cells, so the mirrored cell
            // is a cell.
            assert!(below.cell(mi, mj).distance_to(sided.turn.point(p)) < 1e-9);
            let beyond_mm = sided.beyond_mm(p);
            if beyond_mm < 2.0 * cell_mm || beyond_mm > reach_mm {
                continue;
            }
            for ((bar, left), side) in tabbed.bars.iter().zip(&mut lefts).zip(&mut sides) {
                if bar.holds(p, cell_mm) {
                    let web_mm = web_mm(i, j);
                    left.cells += 1;
                    left.thinnest_mm = left.thinnest_mm.min(web_mm);
                    left.thickest_mm = left.thickest_mm.max(web_mm);
                    let (_, across_mm) = bar.offsets_mm(p);
                    *side = (side.0.min(across_mm), side.1.max(across_mm));
                    left.across_mm = side.1 - side.0;
                }
            }
            if tabbed.off_bars_mm(p) >= clear_mm
                && top.surface.domain_holds(p, 0.0)
                && bottom.surface.domain_holds(sided.turn.point(p), 0.0)
            {
                let web_mm = web_mm(i, j);
                away.cells += 1;
                away.most_mm = away.most_mm.max(web_mm);
                away.least_mm = away.least_mm.min(web_mm);
            }
        }
    }
    // Across each bar, on lines a cell apart in the nearer two thirds
    // of the ring: how wide the stock stands at the tab's whole
    // thickness.
    for (bar, left) in tabbed.bars.iter().zip(&mut lefts) {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a cell's index, held to the grid"
        )]
        let index = |v: f64, count: usize| ((v / cell_mm).floor().max(0.0) as usize).min(count - 1);
        let (i_of, j_of) = (|x: f64| index(x, nx), |y: f64| index(y, ny));
        let step_mm = cell_mm / 2.0;
        // From where the stretch is farthest behind its chord.
        let mut outward_mm = -bar.back_mm;
        while outward_mm < reach_mm + bar.width_mm {
            outward_mm += cell_mm;
            let on_line = bar.point(outward_mm, 0.0);
            let beyond_mm = sided.beyond_mm(on_line);
            if beyond_mm < 2.0 * cell_mm || beyond_mm > 0.65 * reach_mm {
                continue;
            }
            let (mut wide_mm, mut into_model) = (0.0, false);
            for sign in [1.0, -1.0] {
                let mut across_mm = 0.0;
                loop {
                    let p = bar.point(outward_mm, sign * across_mm);
                    let on_stock =
                        p.x > 0.0 && p.x < stock.width_mm && p.y > 0.0 && p.y < stock.height_mm;
                    // To where the stock is thinner, or the line leaves
                    // the ring both sides' cutters go round in.
                    let beyond_mm = sided.beyond_mm(p);
                    if beyond_mm < cell_mm {
                        // Where the outline bends inward a line across
                        // the bar runs into the model: no width is read
                        // from it.
                        into_model = true;
                        break;
                    }
                    if !on_stock
                        || beyond_mm > reach_mm
                        || web_mm(i_of(p.x), j_of(p.y)) < bar.thickness_mm - 0.02
                    {
                        break;
                    }
                    across_mm += step_mm;
                }
                wide_mm += across_mm - step_mm;
            }
            if !into_model {
                left.narrowest_mm = left.narrowest_mm.min(wide_mm);
                left.widest_mm = left.widest_mm.max(wide_mm);
            }
        }
    }
    (lefts, away)
}

/// How wide a tab may be left past its width at its whole thickness,
/// mm: a cutter's diameter (its radius a side: the floor is raised that
/// far round the bar, so no cutter is lower than the tab's top with its
/// centre nearer the bar than its radius, nor cuts lower than it nearer
/// than that with its edge), and half a millimetre a side for the cells
/// of the surface the cutter is dropped on, which hold the raised floor
/// a cell wider, and for the cells the width is measured in.
fn wider_mm(radius_mm: f64) -> f64 {
    2.0 * radius_mm + 1.0
}

/// What both sides leave at each tab, and that elsewhere they leave
/// what they left with no tab (slice 28's `past_the_edge_line_overlaps_
/// or_leaves_a_band`, whose operations and bounds these are). Both
/// flips; the lens by Parallel passes 0.3175 mm apart, the ball by a
/// Waterline and by its rough alone, the spoon by a Waterline (turned
/// over front to back), all with the ball nose at 0 past the edge line.
///
/// - **At each tab the stock left is at least the tab asked for**:
///   over the whole body, from a cell inside one side of the bar to a
///   cell inside the other, it is nowhere thinner than the thickness
///   (within the reading of the edge line, which both sides share), and
///   on every line across the bar that is clear of the model it stands
///   at that thickness at least the width wide. (The spoon's tab at its
///   neck, on an inward bend, has no such line in the finish's narrow
///   ring: its whole body stands, and `no_move_of_any_strategy_enters_
///   a_tab` holds every cutter out of it.) It is thicker by the ridges between passes and the
///   reading at most (a rough leaves up to its step-down more on each
///   face), and wider by [`wider_mm`] at most.
/// - **Away from the tabs** (a cutter's diameter and a millimetre from
///   every bar, and farther) the web is what slice 28 measured: neither side crosses the
///   line, the lens's fin is the ridges', and the ball's and the
///   spoon's fillets are within a tip's radius a side.
#[test]
fn each_tab_is_left_at_its_width_and_thickness() {
    const STEP_OVER: f64 = 0.1;
    const CELL_MM: f64 = 0.25;
    let started = Instant::now();
    let ridge_mm = ridge_mm(BALL_MM, STEP_OVER * 3.175);
    for flip in FLIPS {
        for tabbed in [tabbed_lens(flip), tabbed_ball(flip), tabbed_spoon(flip)] {
            let sided = &tabbed.sided;
            if sided.name == "spoon" && flip == Flip::LeftToRight {
                continue;
            }
            let read_mm = edge_read_mm(sided.name);
            let climb_mm = if sided.name == "spoon" { 0.12 } else { 0.0 };
            let bound_mm = BALL_MM + ridge_mm + climb_mm + read_mm;
            let op = if sided.name == "lens" {
                to_edge("t2", STEP_OVER, 0.0)
            } else {
                SurfaceFinishOp {
                    strategy: FinishStrategy::Waterline,
                    step_down_mm: Some(0.5),
                    adaptive: true,
                    ..to_edge("t2", STEP_OVER, 0.0)
                }
            };
            let (top, bottom) = (
                sided.finish(Face::Top, None, &op),
                sided.finish(Face::Bottom, None, &op),
            );
            let (lefts, away) = left_by(
                &tabbed,
                &top,
                &bottom,
                BALL_NOSE,
                CELL_MM,
                BALL_MM,
                2.0 * BALL_MM + 1.0,
            );
            eprintln!(
                "LEFT {} {flip:?}, finish: away from the tabs the web is {:.4} to {:.4} mm over {} cells",
                sided.name, away.least_mm, away.most_mm, away.cells
            );
            assert!(away.cells > 40, "{}: {} cells", sided.name, away.cells);
            assert!(
                away.least_mm >= -2.0 * read_mm,
                "{} {flip:?}: away from the tabs the sides overlap by {} mm",
                sided.name,
                -away.least_mm
            );
            let most_mm = if sided.name == "lens" {
                2.0 * (ridge_mm + read_mm)
            } else {
                2.0 * bound_mm
            };
            assert!(
                away.most_mm <= most_mm,
                "{} {flip:?}: away from the tabs a fin of {} mm",
                sided.name,
                away.most_mm
            );
            let width_cells_mm = 2.0 * CELL_MM;
            for (index, (bar, left)) in tabbed.bars.iter().zip(&lefts).enumerate() {
                let case = format!("{} {flip:?}, tab {index}", sided.name);
                eprintln!("LEFT {case}, finish: {left:?}");
                assert!(left.cells >= 40, "{case}: {} cells of the body", left.cells);
                assert!(
                    left.thinnest_mm >= bar.thickness_mm - 2.0 * read_mm,
                    "{case}: left {} mm thick, of {} asked",
                    left.thinnest_mm,
                    bar.thickness_mm
                );
                assert!(
                    left.thickest_mm
                        <= bar.thickness_mm + 2.0 * (ridge_mm + climb_mm + read_mm) + 1e-9,
                    "{case}: left {} mm thick, of {} asked",
                    left.thickest_mm,
                    bar.thickness_mm
                );
                // The whole body stands, from a cell inside one side
                // of the bar to a cell inside the other.
                assert!(
                    left.across_mm >= bar.width_mm - 2.0 * width_cells_mm,
                    "{case}: the body stands {} mm across, of {} asked",
                    left.across_mm,
                    bar.width_mm
                );
                // On an inward bend no line across the bar is clear of
                // the model in so narrow a ring.
                assert!(
                    left.narrowest_mm.is_finite() || bar.back_mm > 0.05,
                    "{case}: no line across the bar was measured"
                );
                assert!(
                    left.narrowest_mm >= bar.width_mm - width_cells_mm,
                    "{case}: left {} mm wide, of {} asked",
                    left.narrowest_mm,
                    bar.width_mm
                );
                assert!(
                    left.widest_mm <= bar.width_mm + wider_mm(BALL_MM),
                    "{case}: left {} mm wide, of {} asked",
                    left.widest_mm,
                    bar.width_mm
                );
            }
            if sided.name != "ball" {
                continue;
            }
            // The rough alone, with the end mill: every tab at least
            // what was asked, and thicker by its step-down a face at
            // most.
            let rough = rough_to_edge(0.0);
            let (top, bottom) = (
                sided.rough(Face::Top, &rough),
                sided.rough(Face::Bottom, &rough),
            );
            let step_down_mm = rough
                .step_down_mm
                .or(sided.project.tools[0].step_down_mm)
                .expect("the rough's step-down, or its end mill's");
            let (lefts, _) = left_by(
                &tabbed,
                &top,
                &bottom,
                Cutter::Flat { radius_mm: FLAT_MM },
                CELL_MM,
                2.0 * FLAT_MM,
                f64::INFINITY,
            );
            for (index, (bar, left)) in tabbed.bars.iter().zip(&lefts).enumerate() {
                let case = format!("ball {flip:?}, tab {index}, rough");
                eprintln!("LEFT {case}: {left:?}");
                assert!(left.cells >= 100, "{case}: {} cells", left.cells);
                assert!(
                    left.thinnest_mm >= bar.thickness_mm - 2.0 * read_mm
                        && left.thickest_mm <= bar.thickness_mm + 2.0 * (step_down_mm + read_mm),
                    "{case}: left {} to {} mm thick, of {} asked",
                    left.thinnest_mm,
                    left.thickest_mm,
                    bar.thickness_mm
                );
                assert!(
                    left.narrowest_mm.is_finite()
                        && left.narrowest_mm >= bar.width_mm - width_cells_mm,
                    "{case}: left {} mm wide, of {} asked",
                    left.narrowest_mm,
                    bar.width_mm
                );
            }
        }
    }
    eprintln!("LEFT took {:.1} s", started.elapsed().as_secs_f64());
}

/// A tab that cannot stand is validation's Problem first, and is not a
/// cut: the surface generators refuse the operation by name
/// (`CamError::SurfaceModelTab`, held here by what it says) and never cut round the model as if
/// the tab were not there. A tab thicker than the stock, or with no
/// width (`model_tab_size`); a tab on a profile its model has not
/// (`model_tab_not_on_model`). And two that validation does not see: a
/// tab as wide as its whole outline, and a tab on a model with no edge
/// line where it stands, a heightmap.
///
/// A tab on another model is not this operation's, and a project with
/// one side reads no model tab at all (it is validation's
/// `bottom_side_in_one_sided`): it is cut exactly as it is with none.
#[test]
fn a_tab_that_cannot_stand_is_refused_and_not_cut_away() {
    let tabbed = tabbed_ball(Flip::LeftToRight);
    let good = &tabbed.sided.project;
    let codes = errors;
    let refused = |project: &Project, problem: &str| {
        for face in FACES {
            let mut project = project.clone();
            project.operations = vec![
                Operation::SurfaceRough(rough_to_edge(0.0)).with_face(face),
                Operation::SurfaceFinish(to_edge("t2", 0.4, 0.0)).with_face(face),
            ];
            let view = project.on_side(face).unwrap();
            let [
                Operation::SurfaceRough(rough),
                Operation::SurfaceFinish(finish),
            ] = view.operations.as_slice()
            else {
                panic!("the view has both");
            };
            let said = [
                generate_surface_rough(&view, rough).unwrap_err(),
                generate_surface_finish(&view, finish).unwrap_err(),
            ];
            for (error, op) in said.iter().zip(["o2", "o3"]) {
                assert_eq!(
                    error.to_string(),
                    format!(
                        "operation `{op}` cannot leave tab `tab2` of instance `s` standing: {problem}; nothing is cut round a model whose tab would be cut away"
                    )
                );
            }
        }
    };
    assert!(codes(good).is_empty());

    let mut thick = good.clone();
    thick.model_tabs[1].thickness_mm = 26.5;
    assert_eq!(codes(&thick), ["model_tab_size"]);
    refused(
        &thick,
        "its width and its thickness must each be above 0 and its thickness no more than the stock's",
    );

    let mut flat = good.clone();
    flat.model_tabs[1].width_mm = 0.0;
    assert_eq!(codes(&flat), ["model_tab_size"]);
    refused(
        &flat,
        "its width and its thickness must each be above 0 and its thickness no more than the stock's",
    );

    let mut off = good.clone();
    off.model_tabs[1].profile = 3;
    assert_eq!(codes(&off), ["model_tab_not_on_model"]);
    refused(&off, "it is on no closed outline of its model");

    let mut all_round = good.clone();
    all_round.model_tabs[1].width_mm = 70.0;
    refused(
        &all_round,
        "it is as wide as its model's whole outline; make it narrower, or leave a skin with a negative Past the edge line",
    );

    // A heightmap has no edge line: its underside is flat, and nothing
    // of it is widest anywhere. The relief's picture, `i3`, in a stock
    // cut from both sides.
    let mut picture = dc_project::test_support::relief_project();
    picture.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    picture.model_tabs.push(ModelTab {
        id: TabId::new("tab9"),
        instance: InstanceId::new("i3"),
        profile: 0,
        x_mm: 0.0,
        y_mm: 5.0,
        width_mm: 4.0,
        thickness_mm: 2.0,
        shape: dc_project::TabShape::Rect,
    });
    let finish = SurfaceFinishOp {
        targets: vec![InstanceId::new("i3")],
        ..dc_project::test_support::sample_surface_finish()
    };
    assert_eq!(
        generate_surface_finish(&picture, &finish)
            .unwrap_err()
            .to_string(),
        "operation `o3` cannot leave tab `tab9` of instance `i3` standing: its model has no edge line where it stands (a heightmap has none); delete the tab; nothing is cut round a model whose tab would be cut away"
    );
    picture.model_tabs.clear();
    assert!(generate_surface_finish(&picture, &finish).is_ok());

    // A tab on another model is not this operation's.
    let mut elsewhere = good.clone();
    elsewhere.model_tabs.truncate(1);
    elsewhere.model_tabs[0].instance = InstanceId::new("other");
    let bare = {
        let mut bare = good.clone();
        bare.model_tabs.clear();
        bare
    };
    assert_eq!(
        generate_surface_rough(&elsewhere, &rough_to_edge(0.0)).unwrap(),
        generate_surface_rough(&bare, &rough_to_edge(0.0)).unwrap()
    );

    // One side: no model tab is read, and the cut is what it was.
    let (mut one, mut one_bare) = (good.clone(), bare);
    one.stock.sides = Sides::One;
    one_bare.stock.sides = Sides::One;
    assert_eq!(codes(&one), ["bottom_side_in_one_sided"]);
    assert_eq!(
        generate_surface_rough(&one, &rough_to_edge(0.0)).unwrap(),
        generate_surface_rough(&one_bare, &rough_to_edge(0.0)).unwrap()
    );
    let finish = to_edge("t2", 0.4, 0.0);
    assert_eq!(
        generate_surface_finish(&one, &finish).unwrap(),
        generate_surface_finish(&one_bare, &finish).unwrap()
    );
    // And with two sides the tabs do change the cut.
    assert_ne!(
        generate_surface_finish(good, &finish).unwrap().0,
        generate_surface_finish(&one_bare, &finish).unwrap().0
    );
}
