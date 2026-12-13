// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! S23 to S25 (format 33; `docs/specs/phase-7/design.md`, "The safety
//! pass"; functional S23 to S25): a Surface Rough's and a Surface
//! Finish's program never cuts below the operation's floor, never puts
//! the cutter in a model, and never in material the operation must
//! keep.
//!
//! Everything is made again from the project, never from the toolpath:
//! `dc-cam`'s [`Surface`] of the operation, which is where its floor,
//! its domain and its kept material come from, and
//!
//! - for a **finish**, the surface its generator dropped its cutter on,
//!   `surface.refined(surface_finish_cell_mm(..))`: the generator's
//!   every cutting point, link and plunge is at or above
//!   [`Refined::drop_mm`] there plus the stock to leave, anywhere along
//!   a move;
//! - for a **rough**, the area of each of its levels
//!   ([`surface_rough_areas`]): the cutter's centre is its radius and
//!   the radial leave inside a level's regions, as a Pocket's is inside
//!   its own, at that level's height or above it.
//!
//! # What is checked
//!
//! Every cutting block of the operation's span. Rapids, plunge and feed
//! rates, the stock's edge and the reading back of the toolpath are the
//! pass's other rules, which run on these spans as on any.
//!
//! A **finish**'s block must be a straight move (an arc is
//! [`ExportError::ArcFitViolation`]: none is ever fitted to a surface
//! pass). It is read at both ends and every [`FINISH_STEP_MM`] (0.03 mm)
//! or less between, a quarter of the cutter's radius if that is less:
//! the step the generator itself reads its surface at. At each point:
//!
//! - S23: the tip is at or above the stock's bottom and the operation's
//!   floor there ([`Surface::floor_at`], a tab's top over a tab);
//! - S25: the point is in the operation's domain or within
//!   [`DOMAIN_SLACK_MM`] and the rounding of it, and the cutter's whole
//!   body is clear of what is kept ([`Kept::clear_within`]);
//! - S24: the tip is at or above the drop there plus the stock to
//!   leave.
//!
//! The generator holds a move above the drop over the whole of each of
//! its steps, so a sound program passes at any point of a move, not only
//! at the generator's own; and the surface is cells 0.04 mm or less
//! across, so points 0.03 mm apart read every cell a move's axis
//! crosses. A block that passes is under the surface nowhere for longer
//! than one such step.
//!
//! A **rough**'s block, straight or an arc (the Pocket code's own, at
//! one level, or a helix's turn), is held whole, not at points, exactly
//! as S9 holds a Pocket's: its path lies in a region of a level at or
//! below the block's lowest height, the radius and the radial leave from
//! every edge. A level's area has the models' section at that height
//! (lowered by the axial leave), everything protected above, the
//! neighbours, the kept shapes, the recess's walls and the stock's edge
//! taken off, so that is S24 and S25 at once; a block in the level's
//! bounds and not in its area is at the models
//! ([`ExportError::InsideModel`]), one outside them is in kept material.
//! S23 is the lowest height against the floor, and the kept shapes are
//! asked again of [`Kept`], every quarter radius.
//!
//! # Tolerances
//!
//! A written point is its toolpath point rounded to the last decimal
//! place: at most half a unit on each axis (`safety::tests::surface`
//! measures it). So:
//!
//! - **in height**, S23 and S24: half a unit and [`EPS_MM`], 0.0005 mm
//!   in millimetres and 0.00127 mm in inches with the bundled formats.
//!   Never more than [`MOST_HEIGHT_SLACK_MM`], 0.01 mm, which is what
//!   S24 allows: a format too coarse to hold that is refused;
//! - **in plan**, for a finish: half a unit on two axes, 0.00071 mm or
//!   0.0018 mm. The drop is taken no higher than at any point that near
//!   ([`Refined::drop_within_mm`]), and the kept test likewise; without
//!   it a flat cutter's edge rounded across a cell's side would read a
//!   cell the generator did not;
//! - **in plan**, for a rough: S9's, one unit and the flatten tolerance,
//!   since the level's rings are offsets made within that tolerance and
//!   an arc may be written as chords within it. The arc-fit tolerance is
//!   not in it: no arc is fitted.
//!
//! # S37: a rest rough
//!
//! A rough with `rest_of` is held to its own areas for where it moves,
//! from the project alone ([`surface_rest_centres`]): each level's tool
//! centers, grown by [`S37_MARGIN_MM`]. Over every motion block of the
//! span, rapids too, any part of which is below the stock top: a rapid
//! moves only straight up or down; a feed that does not go down lies in
//! the centers of its level (the highest at or below its lowest point);
//! a feed that goes down lies in the centers of some level at or below
//! its lowest point. Otherwise [`ExportError::RestOutsideItsAreas`].
//!
//! **Fail closed.** A surface that cannot be made, a position that is
//! not known, a point off the surface's area, and a program longer than
//! a generator can make are all refusals.

use dc_cam::carved::{Limits, OnSurface};
use dc_cam::surface::{
    FINISH_STEP_MM, Kept, Refined, RestCentres, RoughArea, Surface, Tip, surface_finish_cell_mm,
    surface_rest_centres, surface_rough_areas,
};
use dc_cam::{Move, MoveKind, Toolpath};
use dc_geometry::{EPS_MM, Point, Point3, Region, Segment, nest, offset, union};
use dc_project::{Operation, PostProcessor, Project, SurfaceFinishOp, SurfaceRoughOp};

use super::{Area, areas_of, in_regions, project_path};
use crate::ExportError;
use crate::parse::{Block, MachineMove, MotionKind};
use crate::safety::{OpSpan, Tolerances, defect, quantum_mm};
use crate::transform::MachineTransform;

/// The most S23 and S24 allow a height for rounding, mm: S24's own
/// figure. A number format whose half unit is more than this (inches to
/// three places) cannot hold a finish to it, and is refused.
const MOST_HEIGHT_SLACK_MM: f64 = 0.01;

/// How far outside its domain a finish's point may be, mm, before the
/// program's rounding: the 0.005 mm a link that stays down may pass
/// outside it (`dc-cam`'s own limit) and the 0.001 mm of the booleans
/// and chords the domain's edge was made with.
const DOMAIN_SLACK_MM: f64 = 0.006;

/// How far past a rest rough's tool centers a move may run, mm (S37):
/// the rounding of the written place, the chords of its rings and of the
/// centers' booleans, several times over. A move through stock another
/// rough cleared is millimeters outside.
const S37_MARGIN_MM: f64 = 0.05;

/// How far inside a rest rough's grown centers a move stays, mm: a move
/// that crosses their edge comes nearer it than this. What is left of
/// [`S37_MARGIN_MM`] past the centers themselves.
const S37_WALL_MM: f64 = 0.01;

/// How far inside an arc of the grown centers the union of a level's
/// grown centers may lay its chords, mm: a fiftieth of the margin
/// past the centers, which [`S37_WALL_MM`] and the rest leave room for.
const S37_UNION_TOLERANCE_MM: f64 = 0.001;

/// Most points one operation's blocks are read at: twice the heights a
/// finish's generator may read (`dc-cam`'s 40 million). A program that
/// would need more is not one a generator wrote.
const MOST_POINTS: u64 = 80_000_000;

/// What a surface operation may cut (module docs).
#[derive(Debug, Clone)]
pub(crate) enum Held {
    /// A Surface Finish.
    Finish(Box<Finish>),
    /// A Surface Rough.
    Rough(Box<Rough>),
}

/// A Surface Finish's material.
#[derive(Debug, Clone)]
pub(crate) struct Finish {
    surface: Surface,
    /// The cell its generator asks its surface for, mm.
    cell_mm: f64,
    /// The stock to leave on the models, mm.
    leave_mm: f64,
}

/// One level of a rough: its height, its area and its bounds.
#[derive(Debug, Clone)]
struct Level {
    z_mm: f64,
    areas: Vec<Area>,
    bounds: Vec<Area>,
}

/// A Surface Rough's material.
#[derive(Debug, Clone)]
pub(crate) struct Rough {
    /// The whole operation's surface: its floor and what it keeps.
    surface: Surface,
    /// Every level, highest first.
    levels: Vec<Level>,
    /// The cutter's radius and what is left beside the models, mm.
    clear_mm: f64,
    /// A rest rough's tool centers at each of its levels, grown by
    /// [`S37_MARGIN_MM`], highest first; `None` for a rough that rests
    /// on none.
    rest: Option<Vec<Level>>,
}

/// A carve on the model's surface (carved-inlay addendum, S35): made
/// from the project by `dc-cam`'s own [`OnSurface`], as its generator
/// makes it, and the run's tool.
#[derive(Debug, Clone)]
pub(crate) struct Carved {
    on: OnSurface,
    /// S35's limits over the surface's cells, worked out once.
    limits: Limits,
    tip: Tip,
}

impl Carved {
    /// The material of the run cut with `tool` on `board` of carve `op`
    /// on the model's surface in `project` (on the male board, the male's
    /// own project, [`dc_cam::carved::male::Male::project`]); `None` for
    /// an operation that is not one, and when its surface or the tool's shape cannot be made,
    /// which the caller treats as unresolved.
    pub(crate) fn of(
        project: &Project,
        op: &Operation,
        tool: &dc_project::Tool,
        board: dc_project::Board,
    ) -> Option<Self> {
        let on = OnSurface::on_board(project, op, board).ok()??;
        let limits = Limits::of(&on.rule()).ok()?;
        let tip = Tip::of(tool).ok()?;
        Some(Self { on, limits, tip })
    }

    /// S35 on the cutting blocks of `span`: the true tool shape swept
    /// along each against the carved surface ([`Limits::check`], as
    /// `dc_cam::carved::check_in_design` does), within half a unit of the
    /// last written place, the flatten tolerance and, with arc fitting,
    /// its tolerance.
    ///
    /// # Errors
    ///
    /// [`ExportError::OutsideCarve`] at the first block that breaks it;
    /// [`ExportError::OffMaterial`] for a block of another operation, or
    /// whose position is not known.
    pub(crate) fn check(
        &self,
        blocks: &[Block],
        post: &PostProcessor,
        transform: &MachineTransform,
        tolerances: Tolerances,
        span: &OpSpan<'_>,
    ) -> Result<(), ExportError> {
        for mv in blocks
            .iter()
            .filter(|b| span.lines.contains(&b.line))
            .filter_map(|b| b.motion.as_ref())
            .filter(|mv| mv.kind.is_cut())
        {
            let off = || ExportError::OffMaterial {
                op: span.op.id().clone(),
                line: mv.line,
            };
            if span.op.id() != &self.on.op {
                return Err(off());
            }
            let (Some(from), Some(to)) = (end(mv, true, transform), end(mv, false, transform))
            else {
                return Err(off());
            };
            let kind = match mv.kind {
                MotionKind::ArcCw | MotionKind::ArcCcw => {
                    let centre = mv.arc_centre().ok_or_else(off)?;
                    let centre = transform
                        .to_project(Point3::new(centre.x, centre.y, to.z), mv.units)
                        .xy();
                    // The project's Y is the machine's turned as the
                    // transform turns it: a mirror flips the sense.
                    let ccw = matches!(mv.kind, MotionKind::ArcCcw) != transform.mirrors_xy();
                    if ccw {
                        MoveKind::ArcCcw { centre }
                    } else {
                        MoveKind::ArcCw { centre }
                    }
                }
                _ => MoveKind::Linear,
            };
            let toolpath = Toolpath {
                moves: vec![
                    Move::rapid(from),
                    Move {
                        kind,
                        to,
                        feed_mm_min: Some(1.0),
                    },
                ],
            };
            let slack_mm = quantum_mm(post, mv.units) / 2.0
                + tolerances.flatten_mm
                + tolerances.arc_fit_mm.unwrap_or(0.0)
                + EPS_MM;
            let found = self
                .limits
                .check(&toolpath, &self.tip, self.on.carved.grid(), slack_mm);
            if let Some(found) = found {
                return Err(ExportError::OutsideCarve {
                    op: span.op.id().clone(),
                    line: mv.line,
                    x_mm: found.at.x,
                    y_mm: found.at.y,
                    z_mm: found.at.z,
                    below_mm: found.below_mm,
                });
            }
        }
        Ok(())
    }
}

impl Held {
    /// The material of Surface Finish `op` in `project`; `None`, which
    /// the caller treats as unresolved, when its surface cannot be made
    /// or its strategy is not one that is built.
    pub(crate) fn of_finish(project: &Project, op: &SurfaceFinishOp) -> Option<Self> {
        let cell_mm = surface_finish_cell_mm(project, op).ok()?;
        let surface = Surface::of_finish(project, op).ok()?;
        (cell_mm.is_finite() && cell_mm > 0.0 && op.leave_mm.is_finite() && op.leave_mm >= 0.0)
            .then(|| {
                Self::Finish(Box::new(Finish {
                    surface,
                    cell_mm,
                    leave_mm: op.leave_mm,
                }))
            })
    }

    /// The material of Surface Rough `op` in `project`; `None` when its
    /// surface or its levels cannot be made.
    pub(crate) fn of_rough(project: &Project, op: &SurfaceRoughOp) -> Option<Self> {
        let surface = Surface::of_rough(project, op).ok()?;
        let mut levels: Vec<Level> = surface_rough_areas(project, op)
            .ok()?
            .into_iter()
            .map(
                |RoughArea {
                     z_mm,
                     regions,
                     bounds,
                 }| Level {
                    z_mm,
                    areas: areas_of(regions, true),
                    bounds: areas_of(bounds, true),
                },
            )
            .collect();
        levels.sort_by(|a, b| b.z_mm.total_cmp(&a.z_mm));
        let clear_mm = surface.tip().radius_mm() + op.leave_radial_mm;
        let rest = surface_rest_centres(project, op).ok()?.map(|levels| {
            let mut rest: Vec<Level> = levels.into_iter().map(rest_level).collect();
            rest.sort_by(|a, b| b.z_mm.total_cmp(&a.z_mm));
            rest
        });
        (clear_mm.is_finite() && clear_mm > 0.0).then(|| {
            Self::Rough(Box::new(Rough {
                surface,
                levels,
                clear_mm,
                rest,
            }))
        })
    }

    /// S23 to S25 on the cutting blocks of `span` (module docs).
    ///
    /// # Errors
    ///
    /// At the first block that breaks a rule:
    /// [`ExportError::BelowSurfaceFloor`], [`ExportError::InsideModel`]
    /// or [`ExportError::InKeptMaterial`];
    /// [`ExportError::ArcFitViolation`] for an arc in a finish;
    /// [`ExportError::OffMaterial`] for a block whose position is not
    /// known or that cannot be read at all.
    pub(crate) fn check(
        &self,
        blocks: &[Block],
        post: &PostProcessor,
        transform: &MachineTransform,
        tolerances: Tolerances,
        span: &OpSpan<'_>,
    ) -> Result<(), ExportError> {
        // A material is for its own operation only.
        let own = match (self, span.op) {
            (Self::Finish(held), Operation::SurfaceFinish(op)) => held.surface.op() == &op.id,
            (Self::Rough(held), Operation::SurfaceRough(op)) => held.surface.op() == &op.id,
            _ => false,
        };
        // S37 reads every motion of a rest rough, rapids too.
        if let (Self::Rough(held), true) = (self, own)
            && let Some(rest) = &held.rest
        {
            held.check_rest(rest, blocks, post, transform, tolerances, span)?;
        }
        let moves = blocks
            .iter()
            .filter(|b| span.lines.contains(&b.line))
            .filter_map(|b| b.motion.as_ref())
            .filter(|mv| mv.kind.is_cut());
        let mut fine = match self {
            Self::Finish(held) => Some(
                held.surface
                    .refined(held.cell_mm)
                    .map_err(|_| defect("a surface's fine cells"))?
                    .0,
            ),
            Self::Rough(_) => None,
        };
        // Each level's area, and its bounds, the last block ended in: a
        // block that starts where the last one ended is held to that area
        // without finding it again (the Pocket checks' memo).
        let mut last = match self {
            Self::Rough(held) => vec![(None, None); held.levels.len()],
            Self::Finish(_) => Vec::new(),
        };
        let mut points_left = MOST_POINTS;
        for mv in moves {
            let off = || ExportError::OffMaterial {
                op: span.op.id().clone(),
                line: mv.line,
            };
            if !own {
                return Err(off());
            }
            let quantum_mm = quantum_mm(post, mv.units);
            let height_mm = quantum_mm / 2.0 + EPS_MM;
            if under(MOST_HEIGHT_SLACK_MM + EPS_MM, height_mm) {
                // The format cannot hold a height to what S24 allows.
                return Err(off());
            }
            let (Some(from), Some(to)) = (end(mv, true, transform), end(mv, false, transform))
            else {
                return Err(off());
            };
            let slack = Slack {
                height_mm,
                plan_mm: quantum_mm * std::f64::consts::FRAC_1_SQRT_2 + EPS_MM,
                level_mm: quantum_mm + tolerances.flatten_mm + EPS_MM,
            };
            let block = Cut {
                op: span.op,
                line: mv.line,
                from,
                to,
            };
            match (self, fine.as_mut()) {
                (Self::Finish(held), Some(fine)) => {
                    if mv.kind != MotionKind::Linear {
                        return Err(ExportError::ArcFitViolation {
                            op: span.op.id().clone(),
                            line: mv.line,
                        });
                    }
                    held.check(&block, slack, fine, &mut points_left)?;
                }
                (Self::Rough(held), _) => {
                    let path = project_path(mv, transform).ok_or_else(off)?;
                    held.check(&block, path, slack, &mut last, &mut points_left)?;
                }
                (Self::Finish(_), None) => return Err(defect("a surface's fine cells")),
            }
        }
        Ok(())
    }
}

/// One level of a rest rough for S37: its tool centers grown by
/// [`S37_MARGIN_MM`], as one area wherever two grown ones overlap. Two
/// centers' regions nearer each other than twice the margin, as either
/// side of a pinch of the level's area (0.04 mm apart on a traced map
/// with no Leave across), grow into each other; held apart, a move
/// along one that starts in the other's margin was read against the
/// other alone, and refused once it left it.
fn rest_level(RestCentres { z_mm, centres }: RestCentres) -> Level {
    let grown: Vec<Region> = centres
        .iter()
        .flat_map(|r| grown_by(r, S37_MARGIN_MM))
        .collect();
    let merged = if grown.len() > 1 {
        union(&grown, &[], S37_UNION_TOLERANCE_MM)
    } else {
        grown
    };
    Level {
        z_mm,
        areas: areas_of(merged, true),
        bounds: Vec::new(),
    }
}

/// `region` grown by `by_mm`: its outline offset out and its holes in,
/// nested again. Nothing when they cannot be nested, so S37 then holds
/// no move (fail closed).
fn grown_by(region: &Region, by_mm: f64) -> Vec<Region> {
    let mut contours = offset(region.outer(), by_mm);
    for hole in region.holes() {
        contours.extend(offset(hole, -by_mm));
    }
    nest(contours)
        .map(|(regions, _)| regions)
        .unwrap_or_default()
}

/// The area of a level's areas, and of its bounds, the last block held
/// there ended in, and where ([`in_regions`]).
type Memo = (Option<(usize, Point)>, Option<(usize, Point)>);

/// What a block may differ from its toolpath move by, mm.
#[derive(Debug, Clone, Copy)]
struct Slack {
    /// In height: half a unit in the last written place.
    height_mm: f64,
    /// In plan, for a finish: half a unit on each of two axes.
    plan_mm: f64,
    /// In plan, for a rough: S9's, one unit and the flatten tolerance.
    level_mm: f64,
}

/// One cutting block, its ends in project space, mm.
#[derive(Debug, Clone, Copy)]
struct Cut<'a> {
    op: &'a Operation,
    line: usize,
    from: Point3,
    to: Point3,
}

impl Cut<'_> {
    fn below_floor(&self, at: Point3, floor_z_mm: f64) -> ExportError {
        ExportError::BelowSurfaceFloor {
            op: self.op.id().clone(),
            line: self.line,
            x_mm: at.x,
            y_mm: at.y,
            z_mm: at.z,
            floor_z_mm,
        }
    }

    fn in_model(&self, at: Point3, by_mm: Option<f64>) -> ExportError {
        ExportError::InsideModel {
            op: self.op.id().clone(),
            line: self.line,
            x_mm: at.x,
            y_mm: at.y,
            z_mm: at.z,
            by_mm,
        }
    }

    fn in_kept(&self, at: Point3) -> ExportError {
        ExportError::InKeptMaterial {
            op: self.op.id().clone(),
            line: self.line,
            x_mm: at.x,
            y_mm: at.y,
            z_mm: at.z,
        }
    }

    fn off(&self) -> ExportError {
        ExportError::OffMaterial {
            op: self.op.id().clone(),
            line: self.line,
        }
    }

    /// The lower of the block's two ends.
    fn lowest(&self) -> Point3 {
        if self.to.z <= self.from.z {
            self.to
        } else {
            self.from
        }
    }

    /// How many steps of `step_mm` or less the block's `length_mm` is
    /// read in, counted against `points_left`; `None` when that is more
    /// points than are left, or the length is not a number.
    fn steps(&self, length_mm: f64, step_mm: f64, points_left: &mut u64) -> Option<u32> {
        let steps = (length_mm / step_mm).ceil().max(1.0);
        if !(steps.is_finite() && steps < f64::from(u32::MAX)) {
            return None;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole number from 1 to under u32::MAX"
        )]
        let steps = steps as u32;
        *points_left = points_left.checked_sub(u64::from(steps) + 1)?;
        Some(steps)
    }
}

/// True when `value` is under `least`, or either is not a number: what
/// cannot be compared has not been shown to be high enough.
fn under(value: f64, least: f64) -> bool {
    value
        .partial_cmp(&least)
        .is_none_or(|order| order == std::cmp::Ordering::Less)
}

/// The start (`start`) or the end of `mv`, project space; `None` when an
/// axis is not known.
fn end(mv: &MachineMove, start: bool, transform: &MachineTransform) -> Option<Point3> {
    let at = if start { mv.from } else { mv.to };
    let p = transform.to_project(Point3::new(at.x?, at.y?, at.z?), mv.units);
    (p.x.is_finite() && p.y.is_finite() && p.z.is_finite()).then_some(p)
}

impl Finish {
    /// S23 to S25 on one straight block of a finish.
    fn check(
        &self,
        block: &Cut<'_>,
        slack: Slack,
        fine: &mut Refined<'_>,
        points_left: &mut u64,
    ) -> Result<(), ExportError> {
        let surface = &self.surface;
        let tip = *surface.tip();
        let (from, to) = (block.from, block.to);
        let step_mm = FINISH_STEP_MM.min(tip.radius_mm() / 4.0);
        let length_mm = from.xy().distance_to(to.xy());
        let steps = block
            .steps(length_mm, step_mm, points_left)
            .ok_or_else(|| block.off())?;
        let top_z_mm = surface.stock_top_z_mm();
        for step in 0..=steps {
            let at = if step == 0 {
                from
            } else if step == steps {
                to
            } else {
                let t = f64::from(step) / f64::from(steps);
                Point3::new(
                    from.x + (to.x - from.x) * t,
                    from.y + (to.y - from.y) * t,
                    from.z + (to.z - from.z) * t,
                )
            };
            let p = at.xy();
            // S23: the stock's bottom, the floor, a tab's top.
            let floor_z_mm = surface.floor_at(p).max(0.0);
            if under(at.z, floor_z_mm - slack.height_mm) {
                return Err(block.below_floor(at, floor_z_mm));
            }
            // S25: in the domain, and the body out of what is kept.
            if !surface.domain_holds(p, DOMAIN_SLACK_MM + slack.plan_mm)
                || !surface
                    .kept()
                    .clear_within(at, slack.plan_mm, slack.height_mm)
            {
                return Err(block.in_kept(at));
            }
            // S24. Nothing above the stock top is material, and the
            // surface is never above it.
            if at.z >= top_z_mm {
                continue;
            }
            let dropped = fine
                .drop_within_mm(&tip, p, slack.plan_mm)
                .map_err(|_| defect("a surface's fine cells"))?;
            // Off the surface's area: nothing says the cutter is clear.
            let allowed_z_mm = dropped.ok_or_else(|| block.off())? + self.leave_mm;
            if under(at.z, allowed_z_mm - slack.height_mm) {
                return Err(block.in_model(at, Some(allowed_z_mm - at.z)));
            }
        }
        Ok(())
    }
}

impl Rough {
    /// S37 on the motion blocks of `span`, a rest rough's (module docs):
    /// below the stock top no rapid moves across, and every feed lies in
    /// the rest's centers, `rest`, at its height.
    ///
    /// # Errors
    ///
    /// [`ExportError::RestOutsideItsAreas`] at the first block that
    /// breaks it; [`ExportError::OffMaterial`] for a cut whose position
    /// is not known.
    fn check_rest(
        &self,
        rest: &[Level],
        blocks: &[Block],
        post: &PostProcessor,
        transform: &MachineTransform,
        tolerances: Tolerances,
        span: &OpSpan<'_>,
    ) -> Result<(), ExportError> {
        let top_mm = self.surface.stock_top_z_mm();
        // The area of each level the last block ended in ([`in_regions`]).
        let mut last: Vec<Option<(usize, Point)>> = vec![None; rest.len()];
        for mv in blocks
            .iter()
            .filter(|b| span.lines.contains(&b.line))
            .filter_map(|b| b.motion.as_ref())
        {
            let quantum_mm = quantum_mm(post, mv.units);
            let height_mm = quantum_mm / 2.0 + EPS_MM;
            let plan_mm = quantum_mm + tolerances.flatten_mm + EPS_MM;
            let (Some(from), Some(to)) = (end(mv, true, transform), end(mv, false, transform))
            else {
                // A rapid whose ends are not known is before the program
                // has a height (the first moves): S2 holds those. A cut
                // that is not known is refused, as S23 to S25 refuse it.
                if mv.kind.is_cut() {
                    return Err(ExportError::OffMaterial {
                        op: span.op.id().clone(),
                        line: mv.line,
                    });
                }
                continue;
            };
            let lowest_mm = from.z.min(to.z);
            if lowest_mm >= top_mm - height_mm {
                continue;
            }
            let outside = || ExportError::RestOutsideItsAreas {
                op: span.op.id().clone(),
                line: mv.line,
                x_mm: to.x,
                y_mm: to.y,
                z_mm: to.z,
            };
            if !mv.kind.is_cut() {
                if from.xy().distance_to(to.xy()) > plan_mm {
                    return Err(outside());
                }
                continue;
            }
            let path = project_path(mv, transform).ok_or_else(outside)?;
            let at_or_below = rest
                .iter()
                .zip(last.iter_mut())
                .filter(|(level, _)| level.z_mm <= lowest_mm + height_mm);
            let held = if to.z < from.z - height_mm {
                // A descent: into some level at or below it.
                at_or_below
                    .into_iter()
                    .any(|(level, last)| in_regions(&level.areas, path, S37_WALL_MM, None, last))
            } else {
                // At a level: in that level's own centers (the highest
                // at or below it, and any other at that height).
                let mut at_or_below = at_or_below.peekable();
                let level_mm = at_or_below.peek().map(|(level, _)| level.z_mm);
                at_or_below
                    .take_while(|(level, _)| level_mm.is_some_and(|z| level.z_mm >= z - height_mm))
                    .any(|(level, last)| in_regions(&level.areas, path, S37_WALL_MM, None, last))
            };
            if !held {
                return Err(outside());
            }
        }
        Ok(())
    }

    /// S23 to S25 on one block of a rough, straight or an arc, whose
    /// path in plan is `path`; `last` holds, for each level, the area and
    /// the bounds the last block held there ended in ([`in_regions`]).
    fn check(
        &self,
        block: &Cut<'_>,
        path: Segment,
        slack: Slack,
        last: &mut [Memo],
        points_left: &mut u64,
    ) -> Result<(), ExportError> {
        let surface = &self.surface;
        let lowest = block.lowest();
        // S23: the stock's bottom and the floor, which for a rough is
        // raised by what it leaves above the models.
        let floor_z_mm = surface.floor_z_mm().max(0.0);
        if under(lowest.z, floor_z_mm - slack.height_mm) {
            return Err(block.below_floor(lowest, floor_z_mm));
        }
        // S24 and S25: in the area of a level at or below the block.
        // Highest first: a level's own cuts are at its height, and a
        // descent to it ends there. At most every level is tried.
        let clearance_mm = self.clear_mm - slack.level_mm;
        let at_or_below = self
            .levels
            .iter()
            .zip(last.iter_mut())
            .filter(|(level, _)| level.z_mm <= lowest.z + slack.height_mm);
        let mut in_bounds = false;
        let mut held = false;
        for (level, (in_area, in_bound)) in at_or_below {
            if in_regions(&level.areas, path, clearance_mm, None, in_area) {
                held = true;
                break;
            }
            in_bounds = in_bounds || in_regions(&level.bounds, path, clearance_mm, None, in_bound);
        }
        if !held {
            return Err(if in_bounds {
                block.in_model(lowest, None)
            } else {
                block.in_kept(lowest)
            });
        }
        // S25 again, of the kept shapes themselves.
        let kept: &Kept = surface.kept();
        if kept.is_empty() {
            return Ok(());
        }
        let length_mm = path.length_mm();
        let steps = block
            .steps(length_mm, surface.tip().radius_mm() / 4.0, points_left)
            .ok_or_else(|| block.off())?;
        for step in 0..=steps {
            let t = f64::from(step) / f64::from(steps);
            let p: Point = path
                .point_at(length_mm * t)
                .map_or(if step == 0 { path.start } else { path.end }, |(p, _)| p);
            let at = Point3::new(p.x, p.y, block.from.z + (block.to.z - block.from.z) * t);
            if !kept.clear_within(at, slack.level_mm, slack.height_mm) {
                return Err(block.in_kept(at));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
