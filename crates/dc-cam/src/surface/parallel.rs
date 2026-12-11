// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceParallel.ts
//   (generateFinishSurfaceParallel: the scanlines, the per-point chain,
//   the pick-up order, the links)
//   src/engine/toolpaths/finishSurface.ts (the order of the checks, the
//   depth limit, the final retract)
//   src/engine/toolpaths/pocket.ts (transitionToCutEntry)

//! Surface Finish with the Parallel strategy
//! (`docs/specs/phase-7/design.md`, "Surface Finish: Parallel"): straight
//! passes at an angle, a spacing apart, each rising and falling over the
//! surface with the tool's own shape.
//!
//! A pass is a line across where the cutter's centre may be
//! ([`Surface::domain`], and never nearer the stock's edge than the
//! cutter's radius), sampled along its length. Each sample is put
//! through upstream's chain, in upstream's order:
//!
//! 0. the pass is cut down to what the slope range lets it cut, when
//!    one is set ([`SlopeDomain`]): it breaks where it leaves the
//!    range, and is never ridden or lifted across what is left out;
//! 1. the pass is split where the floor under it changes (a tab);
//! 2. its pieces are put in cutting order;
//! 3. each point is asked the lowest the cutter may be there
//!    ([`Refined::drop_mm`]) plus the stock to leave;
//! 4. the pass is broken where the models' surface is under a floor
//!    that is not their own: a Pocket's, or the stock's bottom. It is
//!    not ridden along such a floor, which cuts nothing;
//! 5. what is left of it is followed ([`Probe::follow`]): a point every
//!    [`FOLLOW_STEP_MM`], each as high as the cutter must be anywhere
//!    on the two steps it joins, and at or above the floor;
//! 6. the pass is broken where the cutter's body would be in material
//!    it must keep ([`super::Kept`]). It is never lifted over it.
//!
//! Then the points a straight move can stand in for are merged
//! ([`merged`]), and what is left is cut, joined to the piece before by
//! a link that stays down where that is safe and by a retract, a rapid
//! at safe Z and a plunge where it is not.
//!
//! Changed from upstream:
//!
//! - *The grid is conservative and finer* ([`Surface::refined`]), holds
//!   the floor where no model is, and has the tabs in it; the drop
//!   knows the tapered ball nose.
//! - *No move is under the surface anywhere along it.* A drop is asked
//!   over each step of a pass, not at its points, and a point is as
//!   high as both its steps ask ([`Probe::follow`]). Upstream reads
//!   heights at its samples and adds a point between only where a move
//!   runs a quarter of a cell under.
//! - *A link that stays down follows the surface* where its straight
//!   line would run under it, as a pass does. Whether it stays down is
//!   upstream's test, with the stock to leave in it, which upstream
//!   leaves out; and it must stay inside the domain, which upstream
//!   asks only of a slope range. With a slope range it must stay
//!   inside that too, as upstream's must.
//! - *A slope range leaves the passes where they are.* They are laid
//!   out over the boundary's domain whatever the range, so the two
//!   halves of a range cut the same lines; upstream lays them out over
//!   what the range leaves.
//! - *Conventional and Climb cut every pass one way.* Upstream cuts
//!   both ways whatever the direction.
//! - *Points in a line are merged*, so a flat is two points. Upstream
//!   writes one a sample.
//! - *A descending move is fed so it falls no faster than the plunge
//!   rate* (S26). Upstream feeds every move alike.
//! - *The cutter stays on the stock.*
//! - *The work is bounded*: [`MAX_PASSES`], [`MAX_POINTS`],
//!   [`MAX_CELL_READS`].
//! - There are no add and subtract features: one floor
//!   ([`Surface::floor_z_mm`]) where upstream has one a subtract.
//!
//! # Y-up
//!
//! Re-derived, not copied (the survey's M11 and M12).
//!
//! - *The angle* is counter-clockwise from +X seen from above: a pass at
//!   `angle_deg` runs along `(cos, sin)` of it. Upstream's number is the
//!   same turn in its Y-down frame, which on the machine is the other
//!   way: `+30` here is upstream's `−30`.
//! - *The frame* is `u` along the passes and `v` across them, to the
//!   left of `u`. Passes are cut from the lowest `v`, the first from its
//!   lowest `u`. Upstream starts at its lowest rotated Y, which on the
//!   machine is the far edge and here is the near one.
//! - *Conventional and Climb*, for a spindle turning clockwise seen from
//!   above (M3). The passes step toward `+v`, so the uncut side of a
//!   pass is `+v`. On that side of the cutter its edge moves with the
//!   tool when the tool goes toward `+u` (the edge's velocity there is
//!   `ω × r` with `ω` pointing down and `r` toward `+v`, which is `+u`):
//!   the edge meets the stock moving against the stock's own motion past
//!   the tool, which is conventional milling. So Conventional cuts every
//!   pass toward `+u` and Climb toward `−u`. The 2.5D Profile's rule
//!   says the same: climb is clockwise round a part, where the part is
//!   on the tool's right.

use super::{
    Refined, SlopeDomain, SlopeRange, Surface, Tip, asked_cell_mm, check_leave,
    descent_feed_mm_min, drop_tip_mm, scallop,
};
use crate::context::{OpContext, check_safe_z, rates_of, thickness_mm, tool_of};
use crate::error::CamError;
use crate::tabs::LapRates;
use crate::toolpath::{Move, Toolpath};
use crate::warning::Warning;
use dc_geometry::{EPS_MM, HeightGrid, Point, Point3, Rect, Region};
use dc_project::{FinishDirection, FinishStrategy, Project, SurfaceFinishOp, Tool, ToolKind};

/// Most passes one operation may have. Bounds the work a tiny stepover
/// or scallop height can cause.
pub(super) const MAX_PASSES: u64 = 100_000;

/// Most moves one operation may make. What bounds the memory a
/// toolpath takes.
pub(super) const MAX_POINTS: u64 = 10_000_000;

/// Most heights one operation may read along its passes, at their
/// samples and every [`FOLLOW_STEP_MM`] between: 1 200 m of passes.
/// Most of them are merged into the moves either side, so this is
/// above [`MAX_POINTS`]; it bounds the work of reading them.
pub(super) const MAX_HEIGHTS: u64 = 40_000_000;

/// Most cells of the grid one operation may weigh. A height weighs the
/// cells the cutter may touch, hundreds to thousands for a large cutter
/// on a slope; this bounds the time, whatever the tool and the spacing.
/// It is reckoned before the passes are cut, as every cell of the
/// surface's own grid under the cutter at every height, and counted
/// again as they are.
pub(super) const MAX_CELL_READS: u64 = 100_000_000_000;

/// How long a link that stays down may be, in spacings (upstream's
/// `linkMaxDistance`).
const LINK_SPACINGS: f64 = 2.0;

/// Most points a link is tested at. A link is at most two spacings long
/// and tested every half cell, which the cell's rule keeps to 64; a
/// link that would need more is not kept down.
const MAX_LINK_STEPS: f64 = 256.0;

/// How far outside the domain a link that stays down may pass, mm: the
/// chords of the domain's own edge. Half of what the safety pass allows
/// a cutting point.
pub(super) const DOMAIN_SLACK_MM: f64 = 0.005;

/// How far apart the points of a pass are when it is followed, mm, at
/// most ([`Probe::follow`]). Each point is as high as the cutter must
/// be anywhere within a step of it, so this is how far a cutter stands
/// off a wall it is cut towards, and with the slope how far above a
/// slope it rides, beyond what the fine cell adds
/// ([`super::FINE_CELL_MM`]): together under a tenth of a millimetre.
pub(super) const FOLLOW_STEP_MM: f64 = 0.03;

/// How far over a point it stands in for a straight move may run, mm,
/// measured straight up ([`merged`]); and how far under, which is the
/// rounding of the arithmetic and no more: every point is as low as its
/// steps allow.
const MERGE_ABOVE_MM: f64 = 0.004;
const MERGE_BELOW_MM: f64 = 1e-9;

/// Two points over one place nearer in height than this are one, mm.
const SAME_POINT_MM: f64 = 1e-9;

/// Floors that differ by more than this are two floors, mm (upstream's
/// `splitSurfaceSegmentOnFloorChange`).
const FLOOR_CHANGE_MM: f64 = 1e-9;

/// How far under the floor the cutter-location surface may be and still
/// be the cutter standing on the floor (upstream's
/// `UNMACHINABLE_SURFACE_EPSILON`).
const UNMACHINABLE_MM: f64 = 1e-6;

/// A stretch of a pass shorter than this is none, mm (upstream).
const MIN_INTERVAL_MM: f64 = 1e-9;

/// An edge of the domain flatter than this across the passes is along
/// them, and crosses none (upstream).
const LEVEL_EDGE_MM: f64 = 1e-9;

/// The domain's arcs are flattened to chords this near them, mm.
const FLATTEN_MM: f64 = 1e-4;

/// The toolpath of Surface Finish `op` on `project`; see
/// [`super::generate_surface_finish`].
#[cfg(test)]
pub(super) fn generate(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    generate_on_lines(project, op, None)
}

/// [`generate`], its passes laid on `lines` when they are given.
pub(super) fn generate_on_lines(
    project: &Project,
    op: &SurfaceFinishOp,
    lines: Option<&PassLines>,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    finish(project, op, lines).map_err(|e| e.for_op(&op.id))
}

/// Where a Parallel finish lays its passes: the range across them, in
/// its own frame, of the domain they are laid over (carved-inlay
/// addendum, capability 211). A finish given another's lines cuts the
/// passes that one cuts, clipped to its own domain, so a flush-up's
/// passes lie on the original finish's lines and leave no seam.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PassLines {
    angle_deg: f64,
    v_min: f64,
    v_max: f64,
}

/// The lines Parallel Surface Finish `op` of `project` lays its passes
/// on; `None` for a finish of another strategy, which has no lines.
///
/// # Errors
///
/// What making its surface refuses, and a domain with no edge.
pub(super) fn pass_lines(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<Option<PassLines>, CamError> {
    if op.strategy != FinishStrategy::Parallel {
        return Ok(None);
    }
    let surface = Surface::of_finish(project, op)?;
    let frame = Frame::of(op.angle_deg);
    let (_, v_min, v_max) = Sweep::of(surface.domain(), frame)
        .ok_or_else(|| CamError::SurfaceEmptyBoundary { op: op.id.clone() })?;
    Ok(Some(PassLines {
        angle_deg: op.angle_deg,
        v_min,
        v_max,
    }))
}

/// The cell Surface Finish `op` asks its surface for, mm: what its
/// generator hands [`Surface::refined`]. See
/// [`super::surface_finish_cell_mm`].
pub(super) fn asked_cell_of(project: &Project, op: &SurfaceFinishOp) -> Result<f64, CamError> {
    let asked = || -> Result<f64, CamError> {
        refuse_unbuilt(op)?;
        Ok(Setup::of(project, op)?.asked_cell_mm())
    };
    asked().map_err(|e| e.for_op(&op.id))
}

/// Refuses what of `op` is not a Parallel finish, by name: the two
/// other strategies, which `super::generate_surface_finish` cuts by
/// their own modules. None is ever passed over: a toolpath that ignored
/// one would not be the one asked for. The cleanup after roughing is
/// cut before the passes (`super::cleanup`).
fn refuse_unbuilt(op: &SurfaceFinishOp) -> Result<(), CamError> {
    let kind = match op.strategy {
        FinishStrategy::Parallel => None,
        FinishStrategy::Waterline => Some("Surface Finish with the Waterline strategy"),
        FinishStrategy::ConstantScallop => {
            Some("Surface Finish with the Constant scallop strategy")
        }
    };
    match kind {
        Some(kind) => Err(CamError::SurfaceNotBuilt {
            op: op.id.clone(),
            name: op.name.clone(),
            kind,
        }),
        None => Ok(()),
    }
}

/// What every pass of an operation is cut with, checked before its
/// models are read.
pub(super) struct Setup<'p> {
    pub(super) tool: &'p Tool,
    pub(super) rates: LapRates,
    pub(super) tip: Tip,
    /// The spacing between passes, mm.
    pub(super) spacing_mm: f64,
    pub(super) thickness_mm: f64,
    /// What the user should know of how the spacing was found.
    pub(super) hints: Vec<Warning>,
}

impl<'p> Setup<'p> {
    /// The cell the operation asks its surface for, mm.
    pub(super) fn asked_cell_mm(&self) -> f64 {
        asked_cell_mm(self.tip.radius_mm(), self.spacing_mm)
    }

    /// Checks `op` in `project`, in upstream's order where it has one:
    /// the targets, the tool, its rates and shape, the scallop height,
    /// the stepover, the leave, then the rest.
    pub(super) fn of(project: &'p Project, op: &SurfaceFinishOp) -> Result<Self, CamError> {
        if op.targets.is_empty() {
            return Err(CamError::SurfaceNoTargets { op: op.id.clone() });
        }
        let mut heights = Vec::with_capacity(op.targets.len());
        for target in &op.targets {
            heights.push((
                target,
                super::rough::target_heights(project, &op.id, target)?,
            ));
        }
        let tool = tool_of(project, &op.id, &op.tool)?;
        let rates = rates_of(tool)?;
        let tip = Tip::of(tool)?;
        let (spacing_mm, hint) = spacing_of(op, tool, &tip)?;
        check_leave(&op.id, "leave_mm", op.leave_mm)?;
        for (target, heights) in heights {
            if let Some((bottom_mm, top_mm)) = heights
                && op.leave_mm > top_mm - bottom_mm + EPS_MM
            {
                return Err(CamError::SurfaceLeaveExceedsModel {
                    op: op.id.clone(),
                    instance: target.clone(),
                    leave_mm: op.leave_mm,
                    height_mm: top_mm - bottom_mm,
                });
            }
        }
        check_safe_z(&op.id, op.safe_z_mm)?;
        if !op.angle_deg.is_finite() {
            return Err(CamError::SurfaceAngle {
                op: op.id.clone(),
                angle_deg: op.angle_deg,
            });
        }
        Ok(Self {
            tool,
            rates,
            tip,
            spacing_mm,
            thickness_mm: thickness_mm(project)?,
            hints: hint.into_iter().collect(),
        })
    }
}

/// The spacing between the passes of `op`, mm, and what the user should
/// know of it: from the scallop height when one is set and the tool has
/// a ball the ridge is inside ([`scallop::scallop_spacing_mm`]), else
/// the stepover times the tool's diameter. A scallop height that is set
/// and does not set the spacing is never passed over in silence: it is
/// an error when it is out of range, and a warning when the tool has no
/// ball or the ridge would be above a tapered ball nose's.
fn spacing_of(
    op: &SurfaceFinishOp,
    tool: &Tool,
    tip: &Tip,
) -> Result<(f64, Option<Warning>), CamError> {
    let by_stepover = || -> Result<f64, CamError> {
        let fraction = op
            .step_over_fraction
            .or(tool.step_over_fraction)
            .ok_or_else(|| CamError::MissingStepOver {
                op: op.id.clone(),
                tool: tool.name.clone(),
                tool_id: tool.id.clone(),
            })?;
        if !(fraction.is_finite() && fraction > 0.0 && fraction <= 1.0) {
            return Err(CamError::InvalidStepOver {
                op: op.id.clone(),
                step_over_fraction: fraction,
            });
        }
        Ok(fraction * tool.diameter_mm)
    };
    let Some(height_mm) = op.scallop_height_mm else {
        return Ok((by_stepover()?, None));
    };
    let out_of_range = |ball_radius_mm| CamError::SurfaceScallopOutOfRange {
        op: op.id.clone(),
        scallop_height_mm: height_mm,
        ball_radius_mm,
    };
    if !(height_mm.is_finite() && height_mm > 0.0) {
        return Err(out_of_range(None));
    }
    let ball_radius_mm = tip.scallop_radius_mm();
    if let Some(radius_mm) = ball_radius_mm
        && height_mm >= radius_mm
    {
        return Err(out_of_range(Some(radius_mm)));
    }
    if let Some(spacing_mm) = scallop::scallop_spacing_mm(tip, height_mm) {
        return Ok((spacing_mm, None));
    }
    let spacing_mm = by_stepover()?;
    // A tapered ball nose past its ball; `None` for a flat and a V.
    let ball_height_mm = match (ball_radius_mm, tip) {
        (Some(_), Tip::Profile { profile, .. }) => Some(profile.tangent_height_mm()),
        _ => None,
    };
    Ok((
        spacing_mm,
        Some(Warning::SurfaceScallopNotUsed {
            op: op.id.clone(),
            scallop_height_mm: height_mm,
            ball_height_mm,
            spacing_mm,
        }),
    ))
}

/// The frame the passes are laid out in: `u` along them, `v` across, to
/// the left of `u`; the project's frame turned by the operation's angle,
/// counter-clockwise seen from above.
#[derive(Debug, Clone, Copy)]
struct Frame {
    cos: f64,
    sin: f64,
}

impl Frame {
    fn of(angle_deg: f64) -> Self {
        // A quarter turn is exact, so a pass along Y has one X.
        let quarters = angle_deg / 90.0;
        if (quarters - quarters.round()).abs() < 1e-12 {
            let (sin, cos) = match quarters.round().rem_euclid(4.0) {
                q if q < 0.5 => (0.0, 1.0),
                q if q < 1.5 => (1.0, 0.0),
                q if q < 2.5 => (0.0, -1.0),
                _ => (-1.0, 0.0),
            };
            return Self { cos, sin };
        }
        let (sin, cos) = angle_deg.to_radians().sin_cos();
        Self { cos, sin }
    }

    /// `p` as (`u`, `v`).
    fn uv(self, p: Point) -> (f64, f64) {
        (
            p.x * self.cos + p.y * self.sin,
            -p.x * self.sin + p.y * self.cos,
        )
    }

    /// The point at (`u`, `v`).
    fn xy(self, u: f64, v: f64) -> Point {
        Point::new(u * self.cos - v * self.sin, u * self.sin + v * self.cos)
    }
}

/// An edge of the domain in the passes' frame, its end of lower `v`
/// first.
#[derive(Debug, Clone, Copy)]
struct Edge {
    u_low: f64,
    v_low: f64,
    u_high: f64,
    v_high: f64,
}

impl Edge {
    /// Where the edge crosses the pass at `v`, by upstream's half-open
    /// rule, so that a corner on a pass is crossed once.
    fn crossing(self, v: f64) -> Option<f64> {
        if self.v_high - self.v_low <= LEVEL_EDGE_MM || !(self.v_low <= v && v < self.v_high) {
            return None;
        }
        let t = (v - self.v_low) / (self.v_high - self.v_low);
        Some(self.u_low + (self.u_high - self.u_low) * t)
    }

    /// The distance from (`u`, `v`) to the edge, mm.
    fn distance_mm(self, u: f64, v: f64) -> f64 {
        let (du, dv) = (self.u_high - self.u_low, self.v_high - self.v_low);
        let length_sq = du * du + dv * dv;
        let t = if length_sq > 0.0 {
            (((u - self.u_low) * du + (v - self.v_low) * dv) / length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (u - (self.u_low + du * t)).hypot(v - (self.v_low + dv * t))
    }
}

/// The domain's edges as the passes meet them going up `v`: the edges
/// that reach a band of `v` are at hand for the passes and the links in
/// it, without every edge being read for every pass.
#[derive(Debug, Clone)]
struct Sweep {
    /// Every edge, by its lower `v`.
    edges: Vec<Edge>,
    /// How many of `edges` have been taken up.
    taken: usize,
    /// The edges that reach the band.
    active: Vec<Edge>,
}

impl Sweep {
    /// The edges of `domain` in `frame`, and the range of `v` they
    /// span; `None` for a domain with no edge.
    fn of(domain: &[Region], frame: Frame) -> Option<(Self, f64, f64)> {
        let mut edges = Vec::new();
        let (mut v_min, mut v_max) = (f64::INFINITY, f64::NEG_INFINITY);
        for contour in domain
            .iter()
            .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        {
            let flat = contour.polyline().with_arcs_flattened(FLATTEN_MM);
            let vertices = flat.vertices();
            for (a, b) in vertices.iter().zip(vertices.iter().cycle().skip(1)) {
                let ((ua, va), (ub, vb)) = (frame.uv(a.point()), frame.uv(b.point()));
                v_min = v_min.min(va);
                v_max = v_max.max(va);
                edges.push(if va <= vb {
                    Edge {
                        u_low: ua,
                        v_low: va,
                        u_high: ub,
                        v_high: vb,
                    }
                } else {
                    Edge {
                        u_low: ub,
                        v_low: vb,
                        u_high: ua,
                        v_high: va,
                    }
                });
            }
        }
        if edges.is_empty() || !(v_min.is_finite() && v_max.is_finite()) {
            return None;
        }
        edges.sort_by(|a, b| a.v_low.total_cmp(&b.v_low));
        Some((
            Self {
                edges,
                taken: 0,
                active: Vec::new(),
            },
            v_min,
            v_max,
        ))
    }

    /// Moves the band up to `v_from..=v_to`. The band only ever moves
    /// up.
    fn advance(&mut self, v_from: f64, v_to: f64) {
        while let Some(edge) = self.edges.get(self.taken)
            && edge.v_low <= v_to
        {
            self.active.push(*edge);
            self.taken += 1;
        }
        self.active.retain(|edge| edge.v_high >= v_from);
    }

    /// The stretches of the pass at `v`, in the band, that are inside
    /// the domain, by `u`, lowest first: the crossings paired even-odd,
    /// as upstream pairs them.
    fn intervals(&self, v: f64) -> Vec<(f64, f64)> {
        let mut crossings: Vec<f64> = self.active.iter().filter_map(|e| e.crossing(v)).collect();
        crossings.sort_by(f64::total_cmp);
        crossings
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|[from, to]| to - from > MIN_INTERVAL_MM)
            .map(|&[from, to]| (from, to))
            .collect()
    }

    /// True when (`u`, `v`), in the band, is inside the domain or within
    /// `slack_mm` of its edge.
    fn holds(&self, u: f64, v: f64, slack_mm: f64) -> bool {
        let beyond = self
            .active
            .iter()
            .filter_map(|e| e.crossing(v))
            .filter(|crossing| *crossing > u)
            .count();
        beyond % 2 == 1
            || self
                .active
                .iter()
                .any(|edge| edge.distance_mm(u, v) <= slack_mm)
    }
}

/// The stretch of the pass at `v` over which the cutter's centre is in
/// `area`, by `u`; `None` when it is nowhere in it.
fn within_area(frame: Frame, area: Rect, v: f64) -> Option<(f64, f64)> {
    // x = u·cos − v·sin and y = u·sin + v·cos, each held to its range.
    let (mut from, mut to) = (f64::NEG_INFINITY, f64::INFINITY);
    for (rate, base, low, high) in [
        (frame.cos, -v * frame.sin, area.min.x, area.max.x),
        (frame.sin, v * frame.cos, area.min.y, area.max.y),
    ] {
        if rate.abs() < 1e-12 {
            if base < low - EPS_MM || base > high + EPS_MM {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - base) / rate, (high - base) / rate);
        from = from.max(a.min(b));
        to = to.min(a.max(b));
    }
    (to > from).then_some((from, to))
}

/// A point a pass is sampled at.
#[derive(Debug, Clone, Copy)]
struct Sample {
    at: Point,
    /// The floor under it, mm ([`Surface::floor_at`]).
    floor_mm: f64,
    /// The floor a pass is split at where it changes, mm
    /// ([`Surface::floor_step_at`]): `floor_mm`, but in a stock cut from
    /// both sides without the edge line, which a pass follows.
    step_mm: f64,
}

/// What answers for heights, and counts what they cost.
pub(super) struct Probe<'s> {
    pub(super) surface: &'s Surface,
    /// What the cutter is dropped on: the models, the floor and the
    /// tabs, up to the stock top, as finely as the cut is held.
    pub(super) fine: Refined<'s>,
    /// The models alone, when the floor is above their own bottom: what
    /// tells a surface the cutter can reach from one under a floor.
    pub(super) models: Option<HeightGrid>,
    pub(super) leave_mm: f64,
    /// How many cells a height read from `models` reads.
    pub(super) cells_a_read: u64,
    /// How many cells may still be read.
    pub(super) cells_left: u64,
}

impl Probe<'_> {
    /// Counts `cells` against the budget.
    fn charge(&mut self, cells: u64) -> Result<(), CamError> {
        match self.cells_left.checked_sub(cells) {
            Some(left) => {
                self.cells_left = left;
                Ok(())
            }
            None => Err(CamError::SurfaceTooFine {
                op: self.surface.op().clone(),
                what: "surface samples",
                count: MAX_CELL_READS.saturating_add(cells),
                limit: MAX_CELL_READS,
            }),
        }
    }

    /// The cutter-location height over the stretch from `a` to `b`,
    /// mm: the drop along it plus the stock to leave. `None` off the
    /// grid.
    pub(super) fn lifted_over_mm(&mut self, a: Point, b: Point) -> Result<Option<f64>, CamError> {
        let before = self.fine.weighed();
        let dropped = self.fine.drop_over_mm(self.surface.tip(), a, b)?;
        self.charge(self.fine.weighed().saturating_sub(before))?;
        Ok(dropped.map(|z| z + self.leave_mm))
    }

    /// The cutter-location height at `p`, mm: the drop plus the stock
    /// to leave. `None` off the grid.
    fn lifted_mm(&mut self, p: Point) -> Result<Option<f64>, CamError> {
        self.lifted_over_mm(p, p)
    }

    /// The height a point of a pass has at `p`, mm, with every clamp:
    /// [`Self::lifted_mm`], and the floor.
    pub(super) fn required_mm(&mut self, p: Point) -> Result<Option<f64>, CamError> {
        Ok(self.lifted_mm(p)?.map(|z| z.max(self.surface.floor_at(p))))
    }

    /// The pass over the straight line from `from` to `to`, on the
    /// surface: a point every [`FOLLOW_STEP_MM`] or less, the two ends
    /// among them, each as high as the cutter must be anywhere on the
    /// steps either side of it, with the stock to leave, and at or
    /// above the floor there.
    ///
    /// No point of the cutter is under the surface anywhere along the
    /// pass. On the step between two points the cutter must be no
    /// higher than [`Refined::drop_over_mm`] gives for that step, which
    /// both points are at or above, and so is the straight move between
    /// them. A wall is crossed in one step: nothing is assumed of the
    /// surface between two heights.
    pub(super) fn follow(&mut self, from: Point, to: Point) -> Result<Vec<Point3>, CamError> {
        let steps = (from.distance_to(to) / FOLLOW_STEP_MM).ceil().max(1.0);
        let at = |step: f64| {
            let t = step / steps;
            Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
        };
        let mut out = Vec::new();
        // What the step before asks, and where it ended.
        let mut before: Option<f64> = None;
        let mut p = from;
        let mut step = 0.0;
        // Bounded by the count made before the passes were cut, and by
        // the budget every height is charged to.
        while step < steps {
            step += 1.0;
            let q = if step < steps { at(step) } else { to };
            let over = self.lifted_over_mm(p, q)?;
            let here = match (before, over) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
            if let Some(z_mm) = here {
                out.push(Point3::new(p.x, p.y, z_mm.max(self.surface.floor_at(p))));
            }
            before = over;
            p = q;
        }
        if let Some(z_mm) = before {
            out.push(Point3::new(to.x, to.y, z_mm.max(self.surface.floor_at(to))));
        }
        Ok(out)
    }

    /// Whether there is anything for a pass to cut at `sample`
    /// (upstream's `hasMachinableSurface`). Always, when the floor is the
    /// models' own bottom: the cutter beside a model stands on it. Under
    /// a floor that is a Pocket's or the stock's bottom, only where the
    /// cutter on the models alone would be at or above that floor, or a
    /// tab holds it up.
    fn machinable(&mut self, sample: Sample) -> Result<bool, CamError> {
        let floor_mm = self.surface.floor_z_mm();
        if self.models.is_none() || sample.floor_mm > floor_mm + FLOOR_CHANGE_MM {
            return Ok(true);
        }
        self.charge(self.cells_a_read)?;
        Ok(self.models.as_ref().is_some_and(|models| {
            drop_tip_mm(models, self.surface.tip(), sample.at)
                .is_some_and(|z| z + self.leave_mm >= floor_mm - UNMACHINABLE_MM)
        }))
    }
}

/// `value` as a count, saturating.
pub(super) fn count_of(value: f64) -> u64 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0 or more; a count too large to hold is the largest"
    )]
    let count = value.max(0.0).min(u64::MAX as f64) as u64;
    count
}

/// How the passes are laid out.
struct Layout<'d> {
    /// What the slope range lets the cutter cut, when one is set.
    slope: Option<&'d SlopeDomain>,
    frame: Frame,
    sweep: Sweep,
    /// The lowest `v` a pass may be at.
    v_min: f64,
    /// How many passes there are.
    passes: u64,
    spacing_mm: f64,
    /// Where the cutter's centre is on the stock.
    on_stock: Rect,
    /// How far apart a pass is sampled, mm.
    sample_mm: f64,
}

impl Layout<'_> {
    /// `v` of pass `k`: half a spacing above the lowest, and a spacing
    /// more each pass (upstream's `rotMinY + stepover / 2`).
    fn v_of(&self, k: u64) -> f64 {
        #[allow(clippy::cast_precision_loss, reason = "at most MAX_PASSES")]
        let k = k as f64;
        self.v_min + (k + 0.5) * self.spacing_mm
    }

    /// The stretches of the pass at `v` the cutter's centre may be on,
    /// whatever the slope range.
    fn covered(&self, sweep: &Sweep, v: f64) -> Vec<(f64, f64)> {
        let Some((from, to)) = within_area(self.frame, self.on_stock, v) else {
            return Vec::new();
        };
        sweep
            .intervals(v)
            .into_iter()
            .map(|(a, b)| (a.max(from), b.min(to)))
            .filter(|(a, b)| b - a > MIN_INTERVAL_MM)
            .collect()
    }

    /// The stretches of the pass at `v` that are cut: [`Self::covered`],
    /// and with a slope range what of each is in it. A pass breaks
    /// where it leaves the range.
    fn stretches(&self, sweep: &Sweep, v: f64) -> Vec<(f64, f64)> {
        let covered = self.covered(sweep, v);
        let Some(slope) = self.slope else {
            return covered;
        };
        let mut out = Vec::new();
        for (a, b) in covered {
            for (from, to) in slope.spans(self.frame.xy(a, v), self.frame.xy(b, v)) {
                let stretch = (a + (b - a) * from, a + (b - a) * to);
                if stretch.1 - stretch.0 > MIN_INTERVAL_MM {
                    out.push(stretch);
                }
            }
        }
        out
    }

    /// How many points the stretch `from..to` is sampled at, less one:
    /// upstream's `sampleCount`.
    fn steps(&self, from: f64, to: f64) -> f64 {
        ((to - from) / self.sample_mm).ceil().max(1.0)
    }
}

/// The moves as they are made.
pub(super) struct Cut<'s> {
    pub(super) probe: Probe<'s>,
    pub(super) rates: LapRates,
    pub(super) safe_z_mm: f64,
    /// The cell of the surface's own grid, mm: what a link's test is
    /// stepped by, as upstream steps it.
    pub(super) cell_mm: f64,
    /// The spacing a link's reach is reckoned from, mm.
    pub(super) spacing_mm: f64,
    /// What the slope range lets the cutter cut, when one is set.
    pub(super) slope: Option<&'s SlopeDomain>,
    pub(super) moves: Vec<Move>,
    /// Where the tool is; `None` before the first move.
    pub(super) at: Option<Point3>,
    /// The lowest a cutting move has ended, mm.
    pub(super) lowest_mm: f64,
}

impl Cut<'_> {
    /// A cutting move to `to`, fed so it falls no faster than the plunge
    /// rate (S26).
    pub(super) fn cut_to(&mut self, to: Point3) {
        let feed_mm_min = match self.at {
            Some(from) => {
                descent_feed_mm_min(from, to, self.rates.feed_mm_min, self.rates.plunge_mm_min)
            }
            None => self.rates.feed_mm_min.min(self.rates.plunge_mm_min),
        };
        self.moves.push(Move::linear(to, feed_mm_min));
        self.lowest_mm = self.lowest_mm.min(to.z);
        self.at = Some(to);
    }

    /// A rapid to `to`.
    fn rapid_to(&mut self, to: Point3) {
        self.moves.push(Move::rapid(to));
        self.at = Some(to);
    }

    /// Straight up to safe Z, when the tool is below it.
    pub(super) fn retract(&mut self) {
        if let Some(at) = self.at
            && at.z < self.safe_z_mm
        {
            self.rapid_to(Point3::new(at.x, at.y, self.safe_z_mm));
        }
    }

    /// The points of a link from `from` to `to` that stays down, after
    /// `from`; `None` when it may not stay down (design, "Surface
    /// Finish: Parallel"): it is longer than two spacings, or leaves the
    /// domain anywhere along it ([`Surface::domain_holds_along`]) or
    /// what a slope range lets it cut, or its straight line
    /// runs more than the cushion under the surface with the stock to
    /// leave on it, or puts the cutter in kept material. A link that
    /// may stay down then follows the
    /// surface wherever its line would run under it, as a pass does.
    fn link(
        &mut self,
        inside: &dyn Fn(Point) -> bool,
        from: Point3,
        to: Point3,
    ) -> Result<Option<Vec<Point3>>, CamError> {
        let length_mm = (to.x - from.x).hypot(to.y - from.y);
        if length_mm > LINK_SPACINGS * self.spacing_mm + EPS_MM {
            return Ok(None);
        }
        // Across what the slope range leaves out is surface the
        // operation was told not to cut: the tool lifts over it.
        if let Some(slope) = self.slope
            && !slope.link_inside(from.xy(), to.xy())
        {
            return Ok(None);
        }
        let steps = (length_mm / (self.cell_mm / 2.0)).ceil().max(1.0);
        if steps > MAX_LINK_STEPS {
            return Ok(None);
        }
        // In the domain all along, as the safety pass holds it, and not
        // only at the points the surface is read at below: an inside
        // corner of the domain's edge narrower than half a cell would
        // otherwise pass between them.
        if !self
            .probe
            .surface
            .domain_holds_along(from.xy(), to.xy(), DOMAIN_SLACK_MM)
        {
            return Ok(None);
        }
        // Upstream's `linkCushion`: how far under the surface the
        // straight line may run and the link still stay down.
        let cushion_mm = (self.cell_mm / 2.0).max(0.001);
        let mut step = 1.0;
        while step < steps {
            let t = step / steps;
            step += 1.0;
            let p = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            if !inside(p) {
                return Ok(None);
            }
            let Some(required_mm) = self.probe.required_mm(p)? else {
                return Ok(None);
            };
            if from.z + (to.z - from.z) * t + cushion_mm < required_mm {
                return Ok(None);
            }
        }
        if !self.probe.surface.kept().segment_is_clear(from, to) {
            return Ok(None);
        }
        if length_mm <= MIN_INTERVAL_MM {
            return Ok(Some(vec![to]));
        }
        // Never below its own straight line, which the kept material
        // was tested against, and never below the surface.
        let mut bent = vec![from];
        for p in self.probe.follow(from.xy(), to.xy())? {
            let along = ((p.x - from.x).hypot(p.y - from.y) / length_mm).clamp(0.0, 1.0);
            let line_mm = from.z + (to.z - from.z) * along;
            bent.push(Point3::new(p.x, p.y, p.z.max(line_mm)));
        }
        // The link ends on the pass it joins: straight down to it where
        // the link's last step asks more than the pass's first.
        bent.push(to);
        let mut points = merged(&bent);
        if !points.is_empty() {
            points.remove(0);
        }
        Ok(Some(points))
    }

    /// Brings the tool to `to`, the start of a run: by a link that stays
    /// down when one may, else up to safe Z, across and down (upstream's
    /// `transitionToCutEntry`). `inside` says whether a point is where
    /// the cutter's centre may be, with the slack a link is given.
    pub(super) fn enter(
        &mut self,
        inside: &dyn Fn(Point) -> bool,
        to: Point3,
    ) -> Result<(), CamError> {
        if let Some(from) = self.at
            && from.z < self.safe_z_mm
        {
            if let Some(link) = self.link(inside, from, to)? {
                for p in link {
                    self.cut_to(p);
                }
                return Ok(());
            }
            self.retract();
        }
        self.rapid_to(Point3::new(to.x, to.y, self.safe_z_mm));
        self.cut_to(to);
        Ok(())
    }

    /// Cuts `chunk`, a stretch of a pass over one floor, in the order
    /// its samples are given: steps 3 to 6 of the chain, then the moves.
    fn cut_chunk(&mut self, frame: Frame, sweep: &Sweep, chunk: &[Sample]) -> Result<(), CamError> {
        let inside = |p: Point| {
            let (u, v) = frame.uv(p);
            sweep.holds(u, v, DOMAIN_SLACK_MM)
        };
        // 3 and 4: lifted, and broken where there is nothing to cut.
        let mut runs: Vec<Vec<Point3>> = Vec::new();
        let mut current: Vec<Point3> = Vec::new();
        for &sample in chunk {
            let lifted = match self.probe.lifted_mm(sample.at)? {
                Some(z_mm) if self.probe.machinable(sample)? => Some(z_mm),
                _ => None,
            };
            match lifted {
                Some(z_mm) => current.push(Point3::new(
                    sample.at.x,
                    sample.at.y,
                    z_mm.max(sample.floor_mm),
                )),
                None => {
                    if current.len() >= 2 {
                        runs.push(std::mem::take(&mut current));
                    }
                    current.clear();
                }
            }
        }
        if current.len() >= 2 {
            runs.push(current);
        }
        for run in runs {
            // 5: followed, no move of it under the surface.
            let (Some(first), Some(last)) = (run.first(), run.last()) else {
                continue;
            };
            let mut refined = self.probe.follow(first.xy(), last.xy())?;
            if self.probe.models.is_some() {
                // The samples were judged on the surface's own grid,
                // which is above the fine cells by up to its cell's
                // rise: what of the run's ends the fine cells put on a
                // floor that is not the models' own is not cut.
                let floor_mm = self.probe.surface.floor_z_mm() + UNMACHINABLE_MM;
                let above = |p: &Point3| p.z > floor_mm;
                let Some(from) = refined.iter().position(above) else {
                    continue;
                };
                let to = refined.iter().rposition(above).unwrap_or(from);
                refined.truncate((to + 2).min(refined.len()));
                refined.drain(..from.saturating_sub(1));
            }
            // 6: broken at kept material.
            let kept = self
                .probe
                .surface
                .kept()
                .split_polyline(&refined, false, None);
            for piece in kept {
                let points = merged(&piece.points);
                let Some((&first, rest)) = points.split_first() else {
                    continue;
                };
                if rest.is_empty() {
                    continue;
                }
                self.enter(&inside, first)?;
                for &p in rest {
                    self.cut_to(p);
                }
            }
            // The count made before the passes were cut is of the
            // heights read; this holds the moves to the same limit.
            let moves = u64::try_from(self.moves.len()).unwrap_or(u64::MAX);
            if moves > MAX_POINTS {
                return Err(CamError::SurfaceTooFine {
                    op: self.probe.surface.op().clone(),
                    what: "toolpath points",
                    count: moves,
                    limit: MAX_POINTS,
                });
            }
        }
        Ok(())
    }
}

/// `points`, which lie over one straight line in plan and go one way
/// along it, as few straight moves that pass over every one of them by
/// no more than [`MERGE_ABOVE_MM`] and under none (but for
/// [`MERGE_BELOW_MM`], the arithmetic's rounding), measured straight up
/// and down. So a flat is its two ends, a slope its two ends, and a
/// move straight up or down keeps both its ends. The first point and
/// the last are always kept as they are.
///
/// From each point kept, the longest move is found that a single slope
/// allows. It ends on one of `points` wherever one at least half as far
/// along holds it up, so a slope ends at the corner of the flat it
/// meets and not over it. Over a rounded top every point is under the
/// chord between its neighbours, and the move ends above the last
/// point it stands in for: the moves then run along a line laid over
/// the points, within the tolerance of them. No move is higher
/// anywhere than the highest of `points`: a point is passed over by no
/// more than it is under that, so a pass over a flat top that nothing
/// stands above is cut at the top's height exactly.
pub(super) fn merged(points: &[Point3]) -> Vec<Point3> {
    let Some(&first) = points.first() else {
        return Vec::new();
    };
    let highest_mm = points.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
    let slopes = |from: Point3, to: Point3| {
        slopes(from, to, MERGE_ABOVE_MM.min((highest_mm - to.z).max(0.0)))
    };
    let mut out = Vec::with_capacity(points.len().min(64));
    out.push(first);
    let mut anchor = first;
    let mut next = 1;
    // Every turn takes at least one point.
    while let Some(&start) = points.get(next) {
        let Some((_, mut low, mut high)) = slopes(anchor, start) else {
            // Straight up or down from the anchor: both ends are kept.
            // The anchor over again is no move.
            if (start.z - anchor.z).abs() > SAME_POINT_MM {
                out.push(start);
                anchor = start;
            }
            next += 1;
            continue;
        };
        // The last point one move from the anchor can stand in for,
        // and the last of them the move can end on.
        let (mut last, mut on) = (next, next);
        for (index, &p) in points.iter().enumerate().skip(next + 1) {
            let Some((slope, low_p, high_p)) = slopes(anchor, p) else {
                break;
            };
            if low.max(low_p) > high.min(high_p) {
                break;
            }
            (low, high) = (low.max(low_p), high.min(high_p));
            last = index;
            if slope >= low && slope <= high {
                on = index;
            }
        }
        let reach = |index: usize| {
            points
                .get(index)
                .map_or(0.0, |p| (p.x - anchor.x).hypot(p.y - anchor.y))
        };
        let over = |index: usize| {
            points
                .get(index)
                .map(|p| Point3::new(p.x, p.y, anchor.z + low * reach(index)))
        };
        let (end, taken) = if on == last || 2.0 * reach(on) >= reach(last) {
            (points.get(on).copied(), on)
        } else if last + 1 == points.len() {
            // The pass ends on its last point: the move stops over the
            // point before it.
            (over(last - 1), last - 1)
        } else {
            (over(last), last)
        };
        let Some(end) = end else { break };
        out.push(end);
        anchor = end;
        next = taken + 1;
    }
    out
}

/// The slope of the move from `from` to `to`, mm up a mm along, and the
/// least and greatest slope of a move from `from` that passes `to`
/// within [`MERGE_BELOW_MM`] under and `above_mm` over; `None` when
/// `to` is straight above or below `from`.
fn slopes(from: Point3, to: Point3, above_mm: f64) -> Option<(f64, f64, f64)> {
    let along_mm = (to.x - from.x).hypot(to.y - from.y);
    if along_mm.is_nan() || along_mm <= 1e-12 {
        return None;
    }
    let up_mm = to.z - from.z;
    Some((
        up_mm / along_mm,
        (up_mm - MERGE_BELOW_MM) / along_mm,
        (up_mm + above_mm) / along_mm,
    ))
}

/// The chunk of `chunks` to cut next and whether to cut it backwards,
/// for a tool at `at`.
///
/// *Both ways* is upstream's pick-up: the chunk whose nearer end is
/// nearest the tool, from that end; the first chunk of all from its
/// lowest `u`. *Conventional* takes them by rising `u` and cuts each
/// toward `+u`; *Climb* by falling `u`, each toward `−u` (the module's
/// notes derive which is which).
fn pick(chunks: &[Vec<Sample>], direction: FinishDirection, at: Option<Point3>) -> (usize, bool) {
    match direction {
        FinishDirection::Conventional => (0, false),
        FinishDirection::Climb => (chunks.len().saturating_sub(1), true),
        FinishDirection::BothWays => {
            let mut best = (0, false);
            let mut nearest_sq = f64::INFINITY;
            for (index, chunk) in chunks.iter().enumerate() {
                let (Some(start), Some(end)) = (chunk.first(), chunk.last()) else {
                    continue;
                };
                let gap_sq = |sample: &Sample| {
                    at.map_or(0.0, |at| {
                        (sample.at.x - at.x).powi(2) + (sample.at.y - at.y).powi(2)
                    })
                };
                let (to_start, to_end) = (gap_sq(start), gap_sq(end));
                if to_start.min(to_end) < nearest_sq {
                    nearest_sq = to_start.min(to_end);
                    best = (index, to_end < to_start);
                }
            }
            best
        }
    }
}

/// [`generate`], before a defect it finds names `op`.
fn finish(
    project: &Project,
    op: &SurfaceFinishOp,
    lines: Option<&PassLines>,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    refuse_unbuilt(op)?;
    let setup = Setup::of(project, op)?;
    let range = SlopeRange::of(&op.id, op.slope_min_deg, op.slope_max_deg)?;
    let surface = Surface::of_finish(project, op)?;
    let mut warnings = setup.hints.clone();
    let nothing_to_cut = !surface.warnings().is_empty();
    warnings.extend(surface.warnings().iter().cloned());
    let lowest_mm = surface
        .targets
        .iter()
        .map(|t| t.z_bottom_mm)
        .fold(f64::INFINITY, f64::min);
    if lowest_mm < -EPS_MM {
        warnings.push(Warning::SurfaceBelowStock {
            op: op.id.clone(),
            by_mm: -lowest_mm,
        });
    }
    if nothing_to_cut {
        return Ok((Toolpath::default(), warnings));
    }
    // A cut round a model that goes through the stock all the way
    // round frees it (`surface_frees_model`).
    warnings.extend(surface.frees());

    let radius_mm = setup.tip.radius_mm();
    let spacing_mm = setup.spacing_mm;
    let too_fine = |what, count| CamError::SurfaceTooFine {
        op: op.id.clone(),
        what,
        count,
        limit: match what {
            "passes" => MAX_PASSES,
            "heights along its passes" => MAX_HEIGHTS,
            _ => MAX_CELL_READS,
        },
    };

    // Where the cutter's centre is on the stock: the off-stock rule
    // every operation is held to.
    let stock = &project.stock;
    let on_stock = Rect {
        min: Point::new(radius_mm, radius_mm),
        max: Point::new(stock.width_mm - radius_mm, stock.height_mm - radius_mm),
    };
    let nowhere = || CamError::SurfaceEmptyBoundary { op: op.id.clone() };
    if !(on_stock.max.x > on_stock.min.x && on_stock.max.y > on_stock.min.y) {
        return Err(nowhere());
    }
    let frame = Frame::of(op.angle_deg);
    let (sweep, domain_low, domain_high) =
        Sweep::of(surface.domain(), frame).ok_or_else(nowhere)?;
    // The passes are laid out over the domain, whatever of it is on the
    // stock: where the cutter would be off the stock a pass has no
    // stretch, and the rest are where they would be on a larger stock.
    // Given another domain's lines at the same angle, over that one's:
    // the passes outside this domain have no stretch.
    let (v_min, v_max) = match lines {
        Some(lines) if lines.angle_deg.to_bits() == op.angle_deg.to_bits() => {
            (lines.v_min, lines.v_max)
        }
        Some(_) => {
            return Err(CamError::internal(
                "a finish was given the lines of a finish at another angle",
            ));
        }
        None => (domain_low, domain_high),
    };
    if v_max.is_nan() || v_min.is_nan() || v_max <= v_min {
        return Err(nowhere());
    }
    // Pass `k` is at `v_min + (k + ½)·spacing`, below `v_max`.
    let passes = count_of(((v_max - v_min) / spacing_mm - 0.5).ceil());
    if passes > MAX_PASSES {
        return Err(too_fine("passes", passes));
    }

    let asked_mm = setup.asked_cell_mm();
    let cell_mm = super::limited_cell_mm(surface.area(), asked_mm);
    // The slope range: measured on the surface's own grid, which the
    // fine cells are then made over. No surface in it is a warning and
    // no moves, never a cut of everything.
    let nothing_in_range = |mut warnings: Vec<Warning>, range: SlopeRange| {
        warnings.push(Warning::SurfaceSlopeEmpty {
            op: op.id.clone(),
            slope_min_deg: range.min_deg(),
            slope_max_deg: range.max_deg(),
        });
        (Toolpath::default(), warnings)
    };
    let mut sloped = None;
    if let Some(range) = range {
        let (grid, reduced) = surface.grid(asked_mm)?;
        let slope = surface.slope_domain_on(&grid, range)?;
        if slope.is_empty() {
            warnings.extend(reduced);
            return Ok(nothing_in_range(warnings, range));
        }
        sloped = Some((slope, grid, reduced));
    }
    let layout = Layout {
        slope: sloped.as_ref().map(|(slope, ..)| slope),
        frame,
        sweep,
        v_min,
        passes,
        spacing_mm,
        on_stock,
        // Upstream's `topSurfaceSampleDistance`.
        sample_mm: cell_mm.max(spacing_mm.min(radius_mm / 2.0)),
    };

    // What the passes will cost, before any of it is spent: the heights
    // read along them, at their samples and every step between.
    let cells_a_read = count_of((2.0 * (radius_mm + cell_mm) / cell_mm).ceil() + 1.0)
        .saturating_pow(2)
        .max(1);
    let mut reads = 0_u64;
    // Whether the cutter may be anywhere at all, whatever the range.
    let mut anywhere = false;
    let mut ahead = layout.sweep.clone();
    for k in 0..layout.passes {
        let v = layout.v_of(k);
        ahead.advance(v, v);
        anywhere = anywhere || (layout.slope.is_some() && !layout.covered(&ahead, v).is_empty());
        for (from, to) in layout.stretches(&ahead, v) {
            reads = reads
                .saturating_add(count_of(layout.steps(from, to)) + 1)
                .saturating_add(count_of(((to - from) / FOLLOW_STEP_MM).ceil()));
        }
        if reads > MAX_HEIGHTS {
            return Err(too_fine("heights along its passes", reads));
        }
    }
    if reads == 0 {
        // The range's surface is all where the boundary keeps the
        // cutter's centre out of.
        if let (true, Some(range)) = (anywhere, range) {
            warnings.extend(sloped.and_then(|(_, _, reduced)| reduced));
            return Ok(nothing_in_range(warnings, range));
        }
        return Err(nowhere());
    }
    let cells = reads.saturating_mul(cells_a_read);
    if cells > MAX_CELL_READS {
        return Err(too_fine("surface samples", cells));
    }

    let (fine, reduced) = match &sloped {
        Some((_, grid, reduced)) => (Refined::new(&surface, grid), reduced.clone()),
        None => surface.refined(asked_mm)?,
    };
    warnings.extend(reduced);
    // The floor is above the models' own bottom: a Pocket's, or the
    // stock's. A pass is then broken where the models are under it.
    let models = if surface.floor_z_mm() > lowest_mm + EPS_MM {
        Some(surface.model_grid(asked_mm)?.0)
    } else {
        None
    };
    let safe_z_mm = setup.thickness_mm + op.safe_z_mm;
    let mut cut = Cut {
        probe: Probe {
            surface: &surface,
            fine,
            models,
            leave_mm: op.leave_mm,
            cells_a_read,
            cells_left: MAX_CELL_READS,
        },
        rates: setup.rates,
        safe_z_mm,
        cell_mm,
        spacing_mm,
        slope: layout.slope,
        moves: Vec::new(),
        at: None,
        lowest_mm: f64::INFINITY,
    };
    let mut sweep = layout.sweep.clone();
    for k in 0..layout.passes {
        let v = layout.v_of(k);
        // A link to this pass starts at most two spacings below it.
        sweep.advance(
            v - LINK_SPACINGS * spacing_mm - 2.0 * DOMAIN_SLACK_MM,
            v + DOMAIN_SLACK_MM,
        );
        // 1: sampled, and split where the floor changes.
        let mut chunks: Vec<Vec<Sample>> = Vec::new();
        for (from, to) in layout.stretches(&sweep, v) {
            let steps = layout.steps(from, to);
            let mut current: Vec<Sample> = Vec::new();
            let mut step = 0.0;
            while step <= steps {
                let at = frame.xy(from + (to - from) * (step / steps), v);
                step += 1.0;
                let floor_mm = surface.floor_at(at);
                let step_mm = surface.floor_step_at(at);
                if current
                    .last()
                    .is_some_and(|last| (last.step_mm - step_mm).abs() > FLOOR_CHANGE_MM)
                {
                    if current.len() >= 2 {
                        chunks.push(std::mem::take(&mut current));
                    }
                    current.clear();
                }
                current.push(Sample {
                    at,
                    floor_mm,
                    step_mm,
                });
            }
            if current.len() >= 2 {
                chunks.push(current);
            }
        }
        // 2: in cutting order.
        while !chunks.is_empty() {
            let (index, backwards) = pick(&chunks, op.direction, cut.at);
            let mut chunk = chunks.remove(index.min(chunks.len() - 1));
            if backwards {
                chunk.reverse();
            }
            cut.cut_chunk(frame, &sweep, &chunk)?;
        }
    }
    cut.retract();

    let lowest_cut_mm = cut.lowest_mm;
    let toolpath = Toolpath { moves: cut.moves };
    if toolpath.moves.is_empty() {
        // Every stretch was under a floor or in kept material.
        warnings.push(Warning::SurfaceNoDepth {
            op: op.id.clone(),
            floor_z_mm: surface.floor_z_mm(),
            top_z_mm: surface.model_top_z_mm().min(surface.stock_top_z_mm()),
        });
        return Ok((toolpath, warnings));
    }
    if let ToolKind::TaperedBallNose {
        flute_length_mm: Some(flute_length_mm),
        ..
    } = setup.tool.cutter
    {
        let by_mm = setup.thickness_mm - lowest_cut_mm - flute_length_mm;
        if by_mm > EPS_MM {
            warnings.push(Warning::SurfaceBeyondFlute {
                op: op.id.clone(),
                flute_length_mm,
                by_mm,
            });
        }
    }
    // Every pass is laid out a radius inside the stock's edge, so this
    // fails only on a defect.
    let ctx = OpContext::new(
        project,
        &op.id,
        setup.tool,
        setup.rates,
        setup.thickness_mm,
        op.safe_z_mm,
    );
    ctx.check_on_stock(&toolpath, radius_mm)?;
    Ok((toolpath, warnings))
}

#[cfg(test)]
pub(super) mod tests;
