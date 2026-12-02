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
//! 1. the pass is split where the floor under it changes (a tab);
//! 2. its pieces are put in cutting order;
//! 3. each point is lifted to the lowest the cutter may be there
//!    ([`drop_tip_mm`]) plus the stock to leave;
//! 4. the pass is broken where the models' surface is under a floor
//!    that is not their own: a Pocket's, or the stock's bottom. It is
//!    not ridden along such a floor, which cuts nothing;
//! 5. each point is held at or above the floor;
//! 6. the heights between its points are read, every half cell and
//!    closer where the surface bends, and a cliff is squared
//!    ([`refine_at_cliffs`]);
//! 7. the pass is broken where the cutter's body would be in material
//!    it must keep ([`super::Kept`]). It is never lifted over it.
//!
//! Then the points a straight move can stand in for are merged
//! ([`merged`]), and what is left is cut, joined to the piece before by
//! a link that stays down where that is safe and by a retract, a rapid
//! at safe Z and a plunge where it is not.
//!
//! Changed from upstream:
//!
//! - *The grid is conservative and finer* ([`Surface::grid`]), holds the
//!   floor where no model is, and has the tabs in it; the drop measures
//!   to a cell's nearest point and knows the tapered ball nose.
//! - *A straight move runs at most 0.002 mm under the heights read
//!   along it*, and those are read every half cell
//!   ([`super::cliffs`]). Upstream reads them at its samples and adds a
//!   point between only where a move runs a quarter of a cell under.
//! - *A link that stays down follows the surface* where its straight
//!   line would run under it, as a pass does. Whether it stays down is
//!   upstream's test, with the stock to leave in it, which upstream
//!   leaves out; and it must stay inside the domain, which upstream
//!   asks only of a slope range.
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

use super::cliffs::refine_at_cliffs;
use super::{Surface, Tip, asked_cell_mm, check_leave, descent_feed_mm_min, drop_tip_mm, scallop};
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

/// Most heights one operation may read along its passes, at their
/// samples and every half cell between, each of which may become a
/// point of the toolpath; and most moves it may then make. What bounds
/// the memory a toolpath takes.
pub(super) const MAX_POINTS: u64 = 10_000_000;

/// Most cells of the grid one operation may read. A height asked at a
/// point reads every cell under the cutter there, so a large cutter on a
/// fine grid costs thousands a point; this bounds the time, whatever the
/// tool and the spacing.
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
const DOMAIN_SLACK_MM: f64 = 0.005;

/// How far under a point it stands in for a straight move may run, and
/// how far over it, mm, measured straight up and down ([`merged`]).
/// With the step [`super::cliffs`] may not see between two heights it
/// reads, 0.004 mm, a cutting move is at most 0.006 mm under the
/// heights asked along it: inside the 0.01 mm S24 allows.
const MERGE_BELOW_MM: f64 = 0.002;
const MERGE_ABOVE_MM: f64 = 0.004;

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
pub(super) fn generate(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    finish(project, op).map_err(|e| e.for_op(&op.id))
}

/// Refuses what of `op` is not built yet, by name: the two other
/// strategies (slices 16 and 17), a slope range (slice 15) and the
/// cleanup after roughing (slice 18). None is ever passed over: a
/// toolpath that ignored one would not be the one asked for.
fn refuse_unbuilt(op: &SurfaceFinishOp) -> Result<(), CamError> {
    let kind = match op.strategy {
        FinishStrategy::Parallel => None,
        FinishStrategy::Waterline => Some("Surface Finish with the Waterline strategy"),
        FinishStrategy::ConstantScallop => {
            Some("Surface Finish with the Constant scallop strategy")
        }
    };
    if let Some(kind) = kind {
        return Err(CamError::SurfaceNotBuilt {
            op: op.id.clone(),
            name: op.name.clone(),
            kind,
        });
    }
    let option = if op.slope_min_deg.is_some() || op.slope_max_deg.is_some() {
        Some("a slope range (slope_min_deg, slope_max_deg)")
    } else if op.cleanup.is_some_and(|c| c.walls || c.floors) {
        Some("the cleanup after roughing (cleanup)")
    } else {
        None
    };
    match option {
        Some(option) => Err(CamError::SurfaceOptionNotBuilt {
            op: op.id.clone(),
            name: op.name.clone(),
            option,
        }),
        None => Ok(()),
    }
}

/// What every pass of an operation is cut with, checked before its
/// models are read.
struct Setup<'p> {
    tool: &'p Tool,
    rates: LapRates,
    tip: Tip,
    /// The spacing between passes, mm.
    spacing_mm: f64,
    thickness_mm: f64,
    /// What the user should know of how the spacing was found.
    hints: Vec<Warning>,
}

impl<'p> Setup<'p> {
    /// Checks `op` in `project`, in upstream's order where it has one:
    /// the targets, the tool, its rates and shape, the scallop height,
    /// the stepover, the leave, then the rest.
    fn of(project: &'p Project, op: &SurfaceFinishOp) -> Result<Self, CamError> {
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
}

/// What answers for heights, and counts what they cost.
struct Probe<'s> {
    surface: &'s Surface,
    /// What the cutter is dropped on: the models, the floor and the
    /// tabs, up to the stock top.
    grid: HeightGrid,
    /// The models alone, when the floor is above their own bottom: what
    /// tells a surface the cutter can reach from one under a floor.
    models: Option<HeightGrid>,
    leave_mm: f64,
    /// How many cells one height reads.
    cells_a_read: u64,
    /// How many cells may still be read.
    cells_left: u64,
}

impl Probe<'_> {
    /// Counts one height against the budget.
    fn charge(&mut self) -> Result<(), CamError> {
        match self.cells_left.checked_sub(self.cells_a_read) {
            Some(left) => {
                self.cells_left = left;
                Ok(())
            }
            None => Err(CamError::SurfaceTooFine {
                op: self.surface.op().clone(),
                what: "surface samples",
                count: MAX_CELL_READS.saturating_add(self.cells_a_read),
                limit: MAX_CELL_READS,
            }),
        }
    }

    /// The cutter-location height at `p`, mm: the drop plus the stock
    /// to leave. `None` off the grid.
    fn lifted_mm(&mut self, p: Point) -> Result<Option<f64>, CamError> {
        self.charge()?;
        Ok(drop_tip_mm(&self.grid, self.surface.tip(), p).map(|z| z + self.leave_mm))
    }

    /// The height a point of a pass has at `p`, mm, with every clamp:
    /// [`Self::lifted_mm`], and the floor.
    fn required_mm(&mut self, p: Point) -> Result<Option<f64>, CamError> {
        Ok(self.lifted_mm(p)?.map(|z| z.max(self.surface.floor_at(p))))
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
        self.charge()?;
        Ok(self.models.as_ref().is_some_and(|models| {
            drop_tip_mm(models, self.surface.tip(), sample.at)
                .is_some_and(|z| z + self.leave_mm >= floor_mm - UNMACHINABLE_MM)
        }))
    }
}

/// `value` as a count, saturating.
fn count_of(value: f64) -> u64 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0 or more; a count too large to hold is the largest"
    )]
    let count = value.max(0.0).min(u64::MAX as f64) as u64;
    count
}

/// How the passes are laid out.
struct Layout {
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

impl Layout {
    /// `v` of pass `k`: half a spacing above the lowest, and a spacing
    /// more each pass (upstream's `rotMinY + stepover / 2`).
    fn v_of(&self, k: u64) -> f64 {
        #[allow(clippy::cast_precision_loss, reason = "at most MAX_PASSES")]
        let k = k as f64;
        self.v_min + (k + 0.5) * self.spacing_mm
    }

    /// The stretches of the pass at `v` the cutter's centre may be on.
    fn stretches(&self, sweep: &Sweep, v: f64) -> Vec<(f64, f64)> {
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

    /// How many points the stretch `from..to` is sampled at, less one:
    /// upstream's `sampleCount`.
    fn steps(&self, from: f64, to: f64) -> f64 {
        ((to - from) / self.sample_mm).ceil().max(1.0)
    }
}

/// The moves as they are made.
struct Cut<'s> {
    probe: Probe<'s>,
    rates: LapRates,
    safe_z_mm: f64,
    cell_mm: f64,
    spacing_mm: f64,
    frame: Frame,
    moves: Vec<Move>,
    /// Where the tool is; `None` before the first move.
    at: Option<Point3>,
    /// The lowest a cutting move has ended, mm.
    lowest_mm: f64,
}

impl Cut<'_> {
    /// A cutting move to `to`, fed so it falls no faster than the plunge
    /// rate (S26).
    fn cut_to(&mut self, to: Point3) {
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
    fn retract(&mut self) {
        if let Some(at) = self.at
            && at.z < self.safe_z_mm
        {
            self.rapid_to(Point3::new(at.x, at.y, self.safe_z_mm));
        }
    }

    /// The points of a link from `from` to `to` that stays down, after
    /// `from`; `None` when it may not stay down (design, "Surface
    /// Finish: Parallel"): it is longer than two spacings, or leaves the
    /// domain, or its straight line runs more than the cushion under
    /// the surface with the stock to leave on it, or puts the cutter in
    /// kept material. A link that may stay down then follows the
    /// surface wherever its line would run under it, as a pass does.
    fn link(
        &mut self,
        sweep: &Sweep,
        from: Point3,
        to: Point3,
    ) -> Result<Option<Vec<Point3>>, CamError> {
        let length_mm = (to.x - from.x).hypot(to.y - from.y);
        if length_mm > LINK_SPACINGS * self.spacing_mm + EPS_MM {
            return Ok(None);
        }
        let steps = (length_mm / (self.cell_mm / 2.0)).ceil().max(1.0);
        if steps > MAX_LINK_STEPS {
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
            let (u, v) = self.frame.uv(p);
            if !sweep.holds(u, v, DOMAIN_SLACK_MM) {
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
        let cell_mm = self.cell_mm;
        let probe = &mut self.probe;
        // Never below its own straight line, which the kept material
        // was tested against, and never below the surface.
        let bent = refine_at_cliffs(
            &[from, to],
            &mut |p| {
                let along = if length_mm > 0.0 {
                    ((p.x - from.x).hypot(p.y - from.y) / length_mm).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let line_mm = from.z + (to.z - from.z) * along;
                Ok(probe.required_mm(p)?.map(|z_mm| z_mm.max(line_mm)))
            },
            cell_mm,
        )?;
        let mut points = merged(&bent);
        if !points.is_empty() {
            points.remove(0);
        }
        Ok(Some(points))
    }

    /// Brings the tool to `to`, the start of a run: by a link that stays
    /// down when one may, else up to safe Z, across and down (upstream's
    /// `transitionToCutEntry`).
    fn enter(&mut self, sweep: &Sweep, to: Point3) -> Result<(), CamError> {
        if let Some(from) = self.at
            && from.z < self.safe_z_mm
        {
            if let Some(link) = self.link(sweep, from, to)? {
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
    /// its samples are given: steps 3 to 7 of the chain, then the moves.
    fn cut_chunk(&mut self, sweep: &Sweep, chunk: &[Sample]) -> Result<(), CamError> {
        // 3 and 4: lifted, and broken where there is nothing to cut.
        let mut runs: Vec<Vec<Point3>> = Vec::new();
        let mut current: Vec<Point3> = Vec::new();
        for &sample in chunk {
            let lifted = match self.probe.lifted_mm(sample.at)? {
                Some(z_mm) if self.probe.machinable(sample)? => Some(z_mm),
                _ => None,
            };
            match lifted {
                // 5: held at or above the floor.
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
            // 6: no straight move under the surface.
            let cell_mm = self.cell_mm;
            let probe = &mut self.probe;
            let refined = refine_at_cliffs(&run, &mut |p| probe.required_mm(p), cell_mm)?;
            // 7: broken at kept material.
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
                self.enter(sweep, first)?;
                for &p in rest {
                    self.cut_to(p);
                }
            }
            // The count made before the passes were cut is of the
            // heights read at half a cell; where the surface bends more
            // are read, and this holds the moves to the same limit.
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
/// along it, without those a straight move can stand in for: a point is
/// dropped when the move between the points kept either side of it
/// passes no more than [`MERGE_BELOW_MM`] under it and no more than
/// [`MERGE_ABOVE_MM`] over it, measured straight up and down. So a flat
/// is its two ends, a slope its two ends, and a move straight up or
/// down, where a cliff was squared, keeps both its ends. Every point
/// dropped is within those of the move that replaces it, however many
/// are dropped in a row.
fn merged(points: &[Point3]) -> Vec<Point3> {
    let Some((&first, rest)) = points.split_first() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(points.len().min(64));
    out.push(first);
    let mut anchor = first;
    // The last point taken and not yet written, with the slopes from
    // the anchor of the moves that pass within the tolerances of it and
    // of every point dropped since the anchor.
    let mut held: Option<(Point3, f64, f64)> = None;
    for &p in rest {
        if let Some((last, low, high)) = held {
            if let Some((slope, low_p, high_p)) = slopes(anchor, p)
                && slope >= low
                && slope <= high
            {
                held = Some((p, low.max(low_p), high.min(high_p)));
                continue;
            }
            out.push(last);
            anchor = last;
        }
        held = match slopes(anchor, p) {
            Some((_, low, high)) => Some((p, low, high)),
            // Straight up or down from the anchor: both ends are kept.
            None => {
                out.push(p);
                anchor = p;
                None
            }
        };
    }
    if let Some((last, ..)) = held {
        out.push(last);
    }
    out
}

/// The slope of the move from `from` to `to`, mm up a mm along, and the
/// least and greatest slope of a move from `from` that passes `to`
/// within [`MERGE_BELOW_MM`] under and [`MERGE_ABOVE_MM`] over; `None`
/// when `to` is straight above or below `from`.
fn slopes(from: Point3, to: Point3) -> Option<(f64, f64, f64)> {
    let along_mm = (to.x - from.x).hypot(to.y - from.y);
    if along_mm.is_nan() || along_mm <= 1e-12 {
        return None;
    }
    let up_mm = to.z - from.z;
    Some((
        up_mm / along_mm,
        (up_mm - MERGE_BELOW_MM) / along_mm,
        (up_mm + MERGE_ABOVE_MM) / along_mm,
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
fn finish(project: &Project, op: &SurfaceFinishOp) -> Result<(Toolpath, Vec<Warning>), CamError> {
    refuse_unbuilt(op)?;
    let setup = Setup::of(project, op)?;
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

    let radius_mm = setup.tip.radius_mm();
    let spacing_mm = setup.spacing_mm;
    let too_fine = |what, count| CamError::SurfaceTooFine {
        op: op.id.clone(),
        what,
        count,
        limit: match what {
            "passes" => MAX_PASSES,
            "toolpath points" => MAX_POINTS,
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
    let (v_min, v_max) = (domain_low, domain_high);
    if v_max.is_nan() || v_min.is_nan() || v_max <= v_min {
        return Err(nowhere());
    }
    // Pass `k` is at `v_min + (k + ½)·spacing`, below `v_max`.
    let passes = count_of(((v_max - v_min) / spacing_mm - 0.5).ceil());
    if passes > MAX_PASSES {
        return Err(too_fine("passes", passes));
    }

    let asked_mm = asked_cell_mm(radius_mm, spacing_mm);
    let cell_mm = super::limited_cell_mm(surface.area(), asked_mm);
    let layout = Layout {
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
    // read along them, at their samples and every half cell between,
    // each of which may become a point of the toolpath.
    let cells_a_read = count_of((2.0 * (radius_mm + cell_mm) / cell_mm).ceil() + 1.0)
        .saturating_pow(2)
        .max(1);
    let mut reads = 0_u64;
    let mut ahead = layout.sweep.clone();
    for k in 0..layout.passes {
        let v = layout.v_of(k);
        ahead.advance(v, v);
        for (from, to) in layout.stretches(&ahead, v) {
            reads = reads
                .saturating_add(count_of(layout.steps(from, to)) + 1)
                .saturating_add(count_of(((to - from) / (cell_mm / 2.0)).ceil()));
        }
        if reads > MAX_POINTS {
            return Err(too_fine("toolpath points", reads));
        }
    }
    if reads == 0 {
        return Err(nowhere());
    }
    let cells = reads.saturating_mul(cells_a_read);
    if cells > MAX_CELL_READS {
        return Err(too_fine("surface samples", cells));
    }

    let (grid, reduced) = surface.grid(asked_mm)?;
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
            grid,
            models,
            leave_mm: op.leave_mm,
            cells_a_read,
            cells_left: MAX_CELL_READS,
        },
        rates: setup.rates,
        safe_z_mm,
        cell_mm,
        spacing_mm,
        frame,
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
                if current
                    .last()
                    .is_some_and(|last| (last.floor_mm - floor_mm).abs() > FLOOR_CHANGE_MM)
                {
                    if current.len() >= 2 {
                        chunks.push(std::mem::take(&mut current));
                    }
                    current.clear();
                }
                current.push(Sample { at, floor_mm });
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
            cut.cut_chunk(&sweep, &chunk)?;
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
mod tests;
