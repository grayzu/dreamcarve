// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceWaterline.ts
//   (generateFinishSurfaceWaterline: the levels' rings from cumulative
//   sections, the projection to contact, the rings added between
//   levels and their limits, the direction by side)
//   src/engine/toolpaths/finishSurface.ts (the levels, the flats'
//   levels, the final retract)
//   src/engine/toolpaths/geometry.ts (applyContourDirectionBySide)
//   src/engine/toolpaths/pocket.ts (transitionToCutEntry,
//   rotateContourToNearestEntry, generateStepLevels)

//! Surface Finish with the Waterline strategy
//! (`docs/specs/phase-7/design.md`, "Surface Finish: Waterline and
//! Constant scallop"): level rings round the models, best on steep
//! sides, with rings added on flats, at tops and wherever the surface
//! between two levels is shallow.
//!
//! # What is cut
//!
//! 1. *Levels* ([`levels`]): the top of what there is to cut, then
//!    every step-down below it, the operation's floor, and the height
//!    of every flat of the models large enough to hold the cutter
//!    (upstream's critical floors). The step-down is the scallop
//!    height's for a ball nose (`spacing · sin(slope)`, upstream's
//!    rule), else the operation's or the tool's.
//! 2. *Sections.* Each level's section of the models is joined to
//!    every section above it, so what is under an overhang is never
//!    followed, and grown by the cutter's radius, the stock to leave
//!    and the stand-off ([`STAND_OFF_MARGIN_MM`]): the level's **area**,
//!    whose outlines are its rings. Each level's area holds the area
//!    of the level above. A cutter taller than it is wide (a V-bit
//!    narrower than 90°, a tapered ball nose) grows each section above
//!    by its radius at that height above its tip instead ([`Reach`]).
//! 3. *Added rings*: between a level's area and the areas of the level
//!    above inside it lies a band of surface no level ring crosses.
//!    Rings are laid in it a spacing apart, measured from the lower
//!    ring inwards, wherever the band is wider than a spacing. An area
//!    with nothing above inside it, a top, is filled the same way to
//!    its middle. Tops and the areas at a flat's height are filled
//!    always (functional 144); every other band only with `adaptive`
//!    on, as it is unless the operation turns it off. So with
//!    `adaptive` no point of a band is farther than a spacing, in plan,
//!    from a ring.
//! 4. *Heights.* A ring's plan is its level's; its height is the
//!    cutter's own. Every point is at the contact height of the cutter
//!    there with the stock to leave ([`Refined::drop_over_mm`], over
//!    each step of the ring, as a Parallel pass is followed), and never
//!    lower than its fall below the ring's level, the height of the
//!    cutter's rim above its tip but no more than its radius, nor than
//!    the floor: `z = max(drop + leave, level − min(h(R), R), floor)`.
//!    A flat cutter's rings are so at their level on any steep side; a
//!    ball's are let down by up to its radius until the ball touches
//!    (upstream's projection to contact, with its limit for a ball
//!    made every cutter's, and the most any cutter falls); and on a
//!    shallow surface every cutter stands on it.
//! 5. *Clipping.* A ring is cut only where the cutter's centre may be
//!    ([`Surface::domain`], and on the stock), where the slope range
//!    lets it ([`SlopeDomain::spans`]), and where the cutter's body is
//!    clear of kept material ([`super::Kept::split_polyline`]). It
//!    breaks there; it is never lifted over.
//! 6. *Order.* The areas nest, each in one of the level below: a tree.
//!    It is cut depth first, so one boss is finished from its top down
//!    to where it joins the next before the next is begun; within an
//!    area the added rings are cut from the innermost outwards, then
//!    the level's own ring.
//! 7. *Links* are Parallel's ([`Cut::enter`]): down along the surface
//!    where every point of the link clears the surface with the stock
//!    to leave, the kept material, the domain and the slope range, and
//!    the link is no longer than two spacings; else a retract, a rapid
//!    at safe Z and a plunge. A closed ring is entered at its point
//!    nearest the tool.
//!
//! # Changed from upstream
//!
//! - *Every ring is on the cutter's contact height*, whatever the
//!   stock to leave, and with every cutter's true shape. Upstream
//!   projects only when nothing is left, and cuts at the level
//!   otherwise, which leaves a ball 0.4 of its radius off a 45° slope.
//!   Upstream also lets a flat cutter fall to the foot of a wall on
//!   every ring; here no ring falls more than `min(h(R), R)` below its
//!   level, and a cutter taller than it is wide stands where its flank
//!   clears what is above (upstream has no tapered ball nose, and lets
//!   a V-bit fall like a flat cutter).
//! - *The rings stand off the section* by what the fine cells may
//!   overstate the surface in plan (a fine cell's diagonal, 0.057 mm,
//!   and the thinning and flattening of the outlines): without it a
//!   ring beside a vertical wall would be lifted to the wall's top.
//!   Upstream's ring is the radius and the leave from its section.
//! - *Round joins*: a ring round a corner is the true offset, an arc.
//!   Upstream mitres.
//! - *One scheme for added rings.* Upstream has projected bands
//!   between matched rings, tip stacks that slice the mesh again
//!   between levels, and terminal caps. Here a band is whatever of a
//!   level's area is not in the areas above, and it is filled from the
//!   lower ring inwards until nothing is left: bands, tops and flats
//!   alike, with the heights from the drop and not from interpolating
//!   between levels. No coarse ring is suppressed.
//! - *The tree for the order*, by containment, where upstream clusters
//!   rings by how far their boxes overlap.
//! - *Limits*: upstream bounds the added rings by twice the model's
//!   footprint in cells. Here the rings' whole length is bounded by
//!   the heights it takes to follow them ([`Limits::heights`]): the
//!   levels' own rings must fit or the operation is refused, and the
//!   added rings are spaced wider to fit in what is left
//!   (`surface_refinement_coarsened`), and stop at
//!   [`MAX_REFINEMENT_RINGS`] (`surface_refinement_truncated`).
//! - *A descending move is fed so it falls no faster than the plunge
//!   rate* (S26), and the cutter stays on the stock.
//! - There are no add and subtract features.
//!
//! # Y-up
//!
//! Re-derived (the survey's M6 and M7). For a spindle turning clockwise
//! seen from above, the cutter's edge on the left of its travel moves
//! with the tool, which is conventional milling, and on the right
//! against it, which is climb (`parallel.rs` derives it from `ω × r`).
//! So **Climb is clockwise round material the tool is outside of**, the
//! material on its right, and counter-clockwise inside a hollow;
//! Conventional is the reverse. An area's outer outline has the
//! material inside it and its holes have it outside, and
//! `dc_geometry` winds outers counter-clockwise and holes clockwise, so
//! Conventional cuts each outline as it is wound and Climb reversed.
//! This is the 2.5D Profile's rule.

use super::constant_scallop::simplified;
use super::parallel::{
    Cut, DOMAIN_SLACK_MM, FOLLOW_STEP_MM, MAX_CELL_READS, MAX_HEIGHTS, MAX_POINTS, Probe, Setup,
    count_of, merged,
};
use super::rough::{LevelsRefused, MAX_LEVELS, flats_mm, levels_of};
use super::{
    Refined, SlopeDomain, SlopeRange, Surface, Tip, WATERLINE_SECTION_BUDGET, boundary, kept,
    scallop,
};
use crate::context::OpContext;
use crate::error::CamError;
use crate::toolpath::Toolpath;
use crate::warning::Warning;
use dc_geometry::{EPS_MM, Point, Point3, Rect, Region, area_mm2, difference, intersection, union};
use dc_project::{FinishDirection, FinishStrategy, Project, SurfaceFinishOp, Tool, ToolKind};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

/// How far a level's outlines may be thinned, mm (upstream's
/// `WATERLINE_SLICE_DECIMATION_TOLERANCE_MM`).
const THINNING_MM: f64 = 0.005;

/// The arcs of a ring are cut as chords this near them, mm.
const RING_FLATTEN_MM: f64 = 0.003;

/// How far a ring's straight moves may run from its outline in plan,
/// beyond the flattening, mm (after slice 21): an outline is a level's
/// section grown, and its corners, most of them the mesh's own a few
/// hundredths of a millimetre apart and nearly in line, were each a
/// move. Points within this of the chord between the points kept either
/// side are left out, as Constant scallop's curves' are
/// ([`super::constant_scallop`]'s `CURVE_TOLERANCE_MM`). With the
/// flattening it is the 0.005 mm the stand-off allows a ring's outline
/// to come nearer the section. The heights are read over the chords
/// themselves, as over any ring, so no move is under the surface for it.
const RING_CHORD_MM: f64 = 0.002;

/// What a ring stands off its section by beyond what is reckoned (a
/// fine cell's diagonal, the thinning and the flattening), mm: the
/// tolerance of the booleans that make its area, and the rounding.
pub(super) const STAND_OFF_MARGIN_MM: f64 = 0.003;

/// How far past its cutter's radius round the models Surface Finish
/// `op` reaches when it cuts *Around the model*, mm: nothing for a
/// strategy that is not a Waterline, whose rings run beside the models'
/// own walls its stock to leave and its stand-off away from them. The
/// stand-off is taken at its most, for the finest cells
/// ([`super::FINE_CELL_MM`]), and a hair over, so a ring beside a wall
/// is inside the domain and not on its edge.
pub(super) fn beyond_mm(op: &SurfaceFinishOp) -> f64 {
    if op.strategy != dc_project::FinishStrategy::Waterline {
        return 0.0;
    }
    let leave_mm = if op.leave_mm.is_finite() {
        op.leave_mm.max(0.0)
    } else {
        0.0
    };
    leave_mm + stand_off_mm(super::FINE_CELL_MM) + 0.005
}

/// How far a ring stands off its section beyond the cutter's radius
/// and the stock to leave, mm, on fine cells of `fine_cell_mm`: what
/// the fine cells may overstate the surface by in plan, a cell's
/// diagonal ([`Refined`]), what thinning and flattening may move an
/// outline, and [`STAND_OFF_MARGIN_MM`]. Without it a ring beside a
/// wall would be held up by the wall's own top.
pub(super) fn stand_off_mm(fine_cell_mm: f64) -> f64 {
    std::f64::consts::SQRT_2 * fine_cell_mm
        + THINNING_MM
        + RING_FLATTEN_MM
        + RING_CHORD_MM
        + STAND_OFF_MARGIN_MM
}

/// Most rings one level may have. A level's areas are matched to the
/// next level's, so this bounds that work; a surface of thousands of
/// separate peaks at one height is a picture's noise.
pub(super) const MAX_RINGS_PER_LEVEL: usize = 2_000;

/// Most rings laid in one band (upstream's cap on
/// `waterlineMaxRingsPerBand`).
pub(super) const MAX_RINGS_PER_BAND: u64 = 20_000;

/// Most rings added between levels in one operation (upstream's
/// `WATERLINE_PROJECTED_MAX_TOTAL_RINGS`).
pub(super) const MAX_REFINEMENT_RINGS: u64 = 20_000;

/// A band with less than this left to fill, mm², has nothing.
const MIN_BAND_MM2: f64 = 1e-3;

/// How far apart a ring is tried for being where the cutter may be,
/// mm, and how near to its edge an end of a piece is found.
const CLIP_STEP_MM: f64 = 0.05;
const CLIP_NEAR_MM: f64 = 1e-4;

/// A stretch of a ring longer than this is first asked for whole, mm:
/// where the cutter is held up by its level alone, one drop answers
/// for all of it.
const WHOLE_STRETCH_MM: f64 = 8.0 * FOLLOW_STEP_MM;

/// How near an area's outline a point of the area above may be and be
/// in it, mm.
const NEST_SLACK_MM: f64 = 0.02;

/// The shortest move along a ring, mm: under half of a thousandth of
/// an inch, the coarsest place a program writes.
const MIN_MOVE_MM: f64 = 0.002;

/// Less than any program writes a height to, mm: a tool this little
/// above where a piece starts is already there.
const UNWRITTEN_MM: f64 = 1e-4;

/// Two rings whose points agree to this, mm, are one.
const SAME_RING_MM: f64 = 1e-4;

/// What bounds a Waterline's work.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    /// Most levels ([`MAX_LEVELS`]).
    pub levels: usize,
    /// Most rings at one level ([`MAX_RINGS_PER_LEVEL`]).
    pub rings_per_level: usize,
    /// Most rings added between levels ([`MAX_REFINEMENT_RINGS`]).
    pub refinement_rings: u64,
    /// Most heights read along the rings ([`MAX_HEIGHTS`]).
    pub heights: u64,
    /// Most moves ([`MAX_POINTS`]).
    pub points: u64,
}

impl Limits {
    /// The limits every operation is held to.
    pub(super) const DEFAULT: Self = Self {
        levels: MAX_LEVELS,
        rings_per_level: MAX_RINGS_PER_LEVEL,
        refinement_rings: MAX_REFINEMENT_RINGS,
        heights: MAX_HEIGHTS,
        points: MAX_POINTS,
    };
}

/// The toolpath of Waterline Surface Finish `op` on `project`; see
/// [`super::generate_surface_finish`].
pub(super) fn generate(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    generate_within(project, op, &Limits::DEFAULT)
}

/// [`generate`] held to `limits`.
pub(super) fn generate_within(
    project: &Project,
    op: &SurfaceFinishOp,
    limits: &Limits,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    traced(project, op, limits).map(|(toolpath, warnings, _)| (toolpath, warnings))
}

/// A piece of a ring as it was cut.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    /// Its points are where the toolpath's moves `first..=last` end.
    pub first: usize,
    pub last: usize,
    /// Whether it is a whole ring.
    pub closed: bool,
    /// Whether it was added between levels, and is not a level's own.
    pub added: bool,
    /// The lowest its cutter's tip might have been, mm: its level less
    /// the cutter's fall, `min(h(R), R)` ([`Reach`]).
    pub bound_mm: f64,
}

/// [`generate_within`], with the pieces of rings its toolpath is made
/// of, in the order they were cut: everything between two pieces is a
/// link or a retract.
pub(super) fn traced(
    project: &Project,
    op: &SurfaceFinishOp,
    limits: &Limits,
) -> Result<(Toolpath, Vec<Warning>, Vec<Piece>), CamError> {
    finish(project, op, limits).map_err(|e| e.for_op(&op.id))
}

/// The cell Waterline `op` asks its surface for, mm; see
/// [`super::surface_finish_cell_mm`].
pub(super) fn asked_cell_of(project: &Project, op: &SurfaceFinishOp) -> Result<f64, CamError> {
    let asked = || -> Result<f64, CamError> {
        refuse_unbuilt(op)?;
        let setup = Setup::of(project, op)?;
        step_down_of(op, &setup)?;
        Ok(setup.asked_cell_mm())
    };
    asked().map_err(|e| e.for_op(&op.id))
}

/// Refuses what of `op` a Waterline does not do: cutting both ways,
/// which a ring has no sense of. It is never passed over. The cleanup
/// after roughing is not this module's: `super::generate_surface_finish`
/// cuts it (`super::cleanup`) and gives the rings the operation without
/// it.
fn refuse_unbuilt(op: &SurfaceFinishOp) -> Result<(), CamError> {
    if op.direction == FinishDirection::BothWays {
        return Err(CamError::SurfaceRingDirection { op: op.id.clone() });
    }
    Ok(())
}

/// The height between the levels of `op`, mm: for a ball nose or a
/// tapered ball nose with a scallop height that sets a spacing, the
/// rise of a surface at the least slope cut over one spacing along it
/// ([`scallop::waterline_step_down_mm`], upstream's
/// `finishScallopWaterlineStepdown`); else the operation's step-down,
/// or the tool's. A tapered ball nose's scallop height past its ball is
/// not used, and [`Setup`] has said so (`surface_scallop_not_used`).
///
/// A step-down that is not a positive number is
/// [`CamError::InvalidStepDown`]; one under
/// [`MIN_WATERLINE_STEP_DOWN_MM`] is [`CamError::SurfaceStepDownTooSmall`].
fn step_down_of(op: &SurfaceFinishOp, setup: &Setup<'_>) -> Result<f64, CamError> {
    let from_scallop = scallop_step_down_mm(setup.tool, op);
    let step_down_mm = match from_scallop {
        Some(step_down_mm) => step_down_mm,
        None => op.step_down_mm.or(setup.tool.step_down_mm).ok_or_else(|| {
            CamError::MissingStepDown {
                op: op.id.clone(),
                tool: setup.tool.name.clone(),
                tool_id: setup.tool.id.clone(),
            }
        })?,
    };
    if !(step_down_mm.is_finite() && step_down_mm > 0.0) {
        Err(CamError::InvalidStepDown {
            op: op.id.clone(),
            step_down_mm,
        })
    } else if step_down_mm < MIN_WATERLINE_STEP_DOWN_MM {
        Err(CamError::SurfaceStepDownTooSmall {
            op: op.id.clone(),
            step_down_mm,
            min_mm: MIN_WATERLINE_STEP_DOWN_MM,
        })
    } else {
        Ok(step_down_mm)
    }
}

/// The step-down a Waterline Surface Finish's scallop height sets with
/// `tool`, mm: for a ball nose, or a tapered ball nose while the ridge
/// is inside its ball (`h < r_tip · (1 − sin taper)`,
/// [`scallop::scallop_spacing_mm`]), with a scallop height that gives a
/// spacing, the spacing times the sine of the least slope
/// ([`scallop::waterline_step_down_mm`]). `None` for any other strategy
/// or tool, with no height, or a height that gives no spacing, when the
/// Step-down field or the tool's step-down is used. What the generator
/// cuts with, and what the editor's Step-down field shows while it is
/// so.
#[must_use]
pub fn scallop_step_down_mm(tool: &Tool, op: &SurfaceFinishOp) -> Option<f64> {
    let ball = matches!(
        tool.cutter,
        ToolKind::BallNose | ToolKind::TaperedBallNose { .. }
    );
    if op.strategy != FinishStrategy::Waterline || !ball {
        return None;
    }
    let tip = Tip::of(tool).ok()?;
    let spacing_mm = scallop::scallop_spacing_mm(&tip, op.scallop_height_mm?)?;
    Some(scallop::waterline_step_down_mm(
        spacing_mm,
        op.slope_min_deg,
    ))
}

/// The heights a Waterline cuts rings at, highest first: `top_mm`, then
/// every `step_down_mm` below it down to `floor_mm`, which is always
/// one, and each of `flats_mm` between them (upstream's
/// `generateStepLevels` with the top and the critical floors added).
/// None when the floor is not below the top.
pub(super) fn levels(
    top_mm: f64,
    floor_mm: f64,
    step_down_mm: f64,
    flats_mm: &[f64],
) -> Result<Vec<f64>, LevelsRefused> {
    let below = levels_of(top_mm, floor_mm, step_down_mm, flats_mm)?;
    if below.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::with_capacity(below.len() + 1);
    out.push(top_mm);
    out.extend(below.iter().map(|level| level.z_mm));
    Ok(out)
}

/// The least height between a Waterline's levels, mm, typed or from a
/// scallop height. A smaller one is not a finish anyone means (a
/// scallop height at a slope of a degree comes to a few thousandths of
/// a millimetre) and would ask for tens of thousands of levels; it is
/// refused by name ([`CamError::SurfaceStepDownTooSmall`]).
pub(crate) const MIN_WATERLINE_STEP_DOWN_MM: f64 = 0.01;

/// How near a level must be to a flat's height to be that flat's, mm:
/// the levels take the flats' heights as they are, so this only covers
/// rounding.
const FLAT_LEVEL_MM: f64 = 1e-6;

/// One piece of a ring as it is laid out, before its heights are read.
#[derive(Debug, Clone)]
struct Run {
    /// Its points in plan, in cutting order; a closed run's last point
    /// is joined to its first.
    points: Vec<Point>,
    closed: bool,
    /// The lowest its cutter's tip may be, mm: the ring's level less the
    /// cutter's fall ([`Reach`]).
    bound_mm: f64,
    /// Whether it was added between levels.
    added: bool,
}

impl Run {
    fn length_mm(&self) -> f64 {
        let open: f64 = self
            .points
            .windows(2)
            .map(|w| match w {
                [a, b] => a.distance_to(*b),
                _ => 0.0,
            })
            .sum();
        match (self.closed, self.points.first(), self.points.last()) {
            (true, Some(first), Some(last)) => open + last.distance_to(*first),
            _ => open,
        }
    }
}

/// An area of a level: a node of the tree the rings are cut in.
#[derive(Debug, Clone)]
struct Node {
    /// Which level, 0 the highest.
    level: usize,
    region: Region,
    /// Its place among the nodes of the level above that are inside
    /// it.
    children: Vec<usize>,
    /// Whether an area of the level below holds it.
    has_parent: bool,
}

/// Where a ring may be cut, in plan.
struct Allowed<'s> {
    surface: &'s Surface,
    on_stock: Rect,
    slope: Option<&'s SlopeDomain>,
}

impl Allowed<'_> {
    /// True when the cutter's centre may be at `p`, or within
    /// `slack_mm` of where it may.
    fn holds(&self, p: Point, slack_mm: f64) -> bool {
        p.x >= self.on_stock.min.x - slack_mm
            && p.x <= self.on_stock.max.x + slack_mm
            && p.y >= self.on_stock.min.y - slack_mm
            && p.y <= self.on_stock.max.y + slack_mm
            && self.surface.domain_holds(p, slack_mm)
    }

    /// `points` cut down to where the cutter's centre may be and the
    /// slope range lets it cut, as runs with `bound_mm`.
    fn runs(&self, points: &[Point], closed: bool, bound_mm: f64, added: bool) -> Vec<Run> {
        let inside = |p: Point| self.holds(p, 0.0);
        let points = simplified(points, closed, RING_CHORD_MM);
        let mut out = Vec::new();
        for (piece, whole) in clipped(&points, closed, &inside) {
            let piece = spaced(&piece, whole);
            if piece.len() < 2 {
                continue;
            }
            match self.slope {
                None => out.push(Run {
                    points: piece,
                    closed: whole,
                    bound_mm,
                    added,
                }),
                Some(slope) => {
                    for (points, closed) in sloped(&piece, whole, slope) {
                        out.push(Run {
                            points,
                            closed,
                            bound_mm,
                            added,
                        });
                    }
                }
            }
        }
        out
    }
}

/// `points` (a ring when `closed`) without the points nearer the one
/// kept before them than [`MIN_MOVE_MM`]; a piece's last point is kept
/// and the one before it dropped instead. A move that short would be
/// written as no move, or, falling, as one at the plunge rate that does
/// not fall.
pub(super) fn spaced(points: &[Point], closed: bool) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        match out.last() {
            Some(last) if last.distance_to(p) < MIN_MOVE_MM => {}
            _ => out.push(p),
        }
    }
    if let (Some(&end), Some(&original)) = (out.last(), points.last())
        && end.distance_to(original) > 0.0
    {
        // The last point was dropped for being near the one before it:
        // it is the one kept, the end of the piece.
        out.pop();
        out.push(original);
    }
    if closed {
        while out.len() > 2
            && out
                .first()
                .zip(out.last())
                .is_some_and(|(a, b)| a.distance_to(*b) < MIN_MOVE_MM)
        {
            out.pop();
        }
    }
    out
}

/// The point `t` of the way from `a` to `b`.
fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// `points` (a ring when `closed`) as the pieces of it where `inside`
/// holds, each with whether it is the whole ring. It is tried every
/// [`CLIP_STEP_MM`], and where it changes the end of the piece is found
/// to [`CLIP_NEAR_MM`], on the inside.
pub(super) fn clipped(
    points: &[Point],
    closed: bool,
    inside: &dyn Fn(Point) -> bool,
) -> Vec<(Vec<Point>, bool)> {
    if points.len() < 2 {
        return Vec::new();
    }
    // The point where `inside` changes between `a`, which is in when
    // `a_in`, and `b`, which is not: the last found inside.
    let crossing = |a: Point, b: Point, a_in: bool| {
        let (mut low, mut high) = (0.0_f64, 1.0_f64);
        let length_mm = a.distance_to(b).max(CLIP_NEAR_MM);
        // Halved until the two are nearer than asked: at most 60 times.
        for _ in 0..60 {
            if (high - low) * length_mm <= CLIP_NEAR_MM {
                break;
            }
            let middle = (low + high) / 2.0;
            if inside(lerp(a, b, middle)) == a_in {
                low = middle;
            } else {
                high = middle;
            }
        }
        lerp(a, b, if a_in { low } else { high })
    };
    let count = if closed {
        points.len()
    } else {
        points.len() - 1
    };
    let mut pieces: Vec<Vec<Point>> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    let mut broken = false;
    let mut first_in = false;
    let mut was_in = false;
    for index in 0..count {
        let (Some(&a), Some(&b)) = (points.get(index), points.get((index + 1) % points.len()))
        else {
            continue;
        };
        if index == 0 {
            was_in = inside(a);
            first_in = was_in;
            if was_in {
                current.push(a);
            }
        }
        let steps = (a.distance_to(b) / CLIP_STEP_MM).ceil().max(1.0);
        let mut before = a;
        let mut step = 1.0;
        while step <= steps {
            let here = if step < steps {
                lerp(a, b, step / steps)
            } else {
                b
            };
            step += 1.0;
            let is_in = inside(here);
            if is_in != was_in {
                broken = true;
                let edge = crossing(before, here, was_in);
                if was_in {
                    current.push(edge);
                    if current.len() >= 2 {
                        pieces.push(std::mem::take(&mut current));
                    }
                    current.clear();
                } else {
                    current.push(edge);
                }
            }
            was_in = is_in;
            before = here;
        }
        if was_in {
            current.push(b);
        }
    }
    if !broken {
        return if first_in {
            // A closed ring's last point is its first again: dropped.
            if closed {
                current.pop();
            }
            vec![(current, closed)]
        } else {
            Vec::new()
        };
    }
    // A ring that ends inside goes on into its first piece.
    if closed && was_in && first_in && !pieces.is_empty() {
        current.pop();
        let first = pieces.remove(0);
        current.extend(first);
        pieces.insert(0, std::mem::take(&mut current));
    } else if current.len() >= 2 {
        pieces.push(current);
    }
    pieces.into_iter().map(|piece| (piece, false)).collect()
}

/// `points` cut down to the stretches `slope` lets a cutter cut, each
/// with whether it is still the whole ring.
pub(super) fn sloped(
    points: &[Point],
    closed: bool,
    slope: &SlopeDomain,
) -> Vec<(Vec<Point>, bool)> {
    let count = if closed {
        points.len()
    } else {
        points.len().saturating_sub(1)
    };
    let mut pieces: Vec<Vec<Point>> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    let mut whole = true;
    for index in 0..count {
        let (Some(&a), Some(&b)) = (points.get(index), points.get((index + 1) % points.len()))
        else {
            continue;
        };
        let spans = slope.spans(a, b);
        let mut reached = 0.0_f64;
        for (from, to) in spans {
            if from > reached + 1e-12 || current.is_empty() {
                if from > 1e-12 || index > 0 {
                    whole = whole && from <= 1e-12 && !current.is_empty();
                }
                if from > reached + 1e-12 && current.len() >= 2 {
                    pieces.push(std::mem::take(&mut current));
                }
                if from > reached + 1e-12 {
                    current.clear();
                }
                if current.is_empty() {
                    current.push(lerp(a, b, from));
                }
            }
            current.push(if to >= 1.0 - 1e-12 { b } else { lerp(a, b, to) });
            reached = to;
        }
        if reached < 1.0 - 1e-12 {
            whole = false;
            if current.len() >= 2 {
                pieces.push(std::mem::take(&mut current));
            }
            current.clear();
        }
    }
    if whole && closed && current.len() >= 2 {
        current.pop();
        return vec![(current, true)];
    }
    if closed && !pieces.is_empty() && current.len() >= 2 {
        // The ring's end runs on into its beginning when both are in.
        let starts_at_first = pieces
            .first()
            .and_then(|p| p.first())
            .zip(points.first())
            .is_some_and(|(a, b)| a.distance_to(*b) <= 1e-12);
        if starts_at_first {
            current.pop();
            let first = pieces.remove(0);
            current.extend(first);
            pieces.insert(0, std::mem::take(&mut current));
        }
    }
    if current.len() >= 2 {
        pieces.push(current);
    }
    pieces.into_iter().map(|piece| (piece, false)).collect()
}

/// The outline `contour` of an area as a ring's points, wound for
/// `direction`: an outer outline (`outer`) has the material inside it,
/// a hole outside it (the module's notes derive the winding).
fn ring_points(
    contour: &dc_geometry::Contour,
    outer: bool,
    direction: FinishDirection,
) -> Vec<Point> {
    let flat = contour.polyline().with_arcs_flattened(RING_FLATTEN_MM);
    let mut points: Vec<Point> = flat.vertices().iter().map(|v| v.point()).collect();
    let doubled: f64 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    // Climb is clockwise round material the tool is outside of.
    let want_ccw = outer == (direction != FinishDirection::Climb);
    if (doubled > 0.0) != want_ccw {
        points.reverse();
    }
    points
}

/// The middle of the box round `region`.
fn middle_of(region: &Region) -> Point {
    let (mut low, mut high) = (
        Point::new(f64::INFINITY, f64::INFINITY),
        Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    for v in region.outer().polyline().vertices() {
        let p = v.point();
        low = Point::new(low.x.min(p.x), low.y.min(p.y));
        high = Point::new(high.x.max(p.x), high.y.max(p.y));
    }
    Point::new((low.x + high.x) / 2.0, (low.y + high.y) / 2.0)
}

/// The tree of the levels' areas: each area's children are the areas
/// of the level above that lie in it. `areas` is each level's, highest
/// first.
fn tree(areas: Vec<Vec<Region>>) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    // Where each level's nodes start.
    let mut starts = Vec::with_capacity(areas.len() + 1);
    for (level, regions) in areas.into_iter().enumerate() {
        starts.push(nodes.len());
        nodes.extend(regions.into_iter().map(|region| Node {
            level,
            region,
            children: Vec::new(),
            has_parent: false,
        }));
    }
    starts.push(nodes.len());
    for pair in starts.windows(3) {
        let &[upper_from, lower_from, lower_to] = pair else {
            continue;
        };
        let lower: Vec<(usize, Option<kept::Outline>)> = (lower_from..lower_to)
            .map(|index| {
                let outline = nodes.get(index).and_then(|node| {
                    kept::Outline::of(std::slice::from_ref(&node.region), NEST_SLACK_MM)
                });
                (index, outline)
            })
            .collect();
        for child in upper_from..lower_from {
            let Some(node) = nodes.get(child) else {
                continue;
            };
            // A few of its corners: an area above is in one area below
            // or, where the two share a wall, on its outline.
            let vertices = node.region.outer().polyline().vertices();
            let stride = (vertices.len() / 8).max(1);
            let probes: Vec<Point> = vertices.iter().step_by(stride).map(|v| v.point()).collect();
            let parent = lower.iter().find_map(|(index, outline)| {
                let outline = outline.as_ref()?;
                probes
                    .iter()
                    .all(|&p| {
                        outline.contains(p)
                            || outline
                                .edge_distance_mm(p)
                                .is_some_and(|d| d <= NEST_SLACK_MM)
                    })
                    .then_some(*index)
            });
            if let Some(parent) = parent {
                if let Some(node) = nodes.get_mut(parent) {
                    node.children.push(child);
                }
                if let Some(node) = nodes.get_mut(child) {
                    node.has_parent = true;
                }
            }
        }
    }
    nodes
}

/// The nodes of `nodes` in cutting order: depth first from the lowest
/// level's areas and from every area nothing below holds, an area
/// after everything inside it; brothers by their boxes' middles, lowest
/// Y first and then lowest X.
fn cutting_order(nodes: &[Node]) -> Vec<usize> {
    let by_place = |ids: &mut Vec<usize>| {
        ids.sort_by(|&a, &b| {
            let place = |id: usize| nodes.get(id).map(|n| middle_of(&n.region));
            match (place(a), place(b)) {
                (Some(p), Some(q)) => {
                    p.y.total_cmp(&q.y)
                        .then(p.x.total_cmp(&q.x))
                        .then(a.cmp(&b))
                }
                _ => a.cmp(&b),
            }
        });
    };
    // The highest roots first, so that what stands alone at a level is
    // cut on the way down.
    let mut roots: Vec<usize> = (0..nodes.len())
        .filter(|&id| nodes.get(id).is_some_and(|n| !n.has_parent))
        .collect();
    by_place(&mut roots);
    roots.sort_by_key(|&id| nodes.get(id).map_or(0, |n| n.level));
    let mut order = Vec::with_capacity(nodes.len());
    let mut stack: Vec<(usize, bool)> = roots.into_iter().rev().map(|id| (id, false)).collect();
    while let Some((id, expanded)) = stack.pop() {
        if expanded {
            order.push(id);
            continue;
        }
        stack.push((id, true));
        let mut children = nodes
            .get(id)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        by_place(&mut children);
        stack.extend(children.into_iter().rev().map(|child| (child, false)));
    }
    order
}

/// What of `region` is more than `spacing_mm` inside it and not in
/// `children`, the areas above: the first step of its band, and how
/// much there is of it, mm².
fn first_step(region: &Region, children: &[Region], spacing_mm: f64) -> (Vec<Region>, f64) {
    let inner = boundary::inset(std::slice::from_ref(region), spacing_mm);
    let left_mm2 = if children.is_empty() {
        area_mm2(&inner)
    } else {
        area_mm2(&difference(
            &inner,
            children,
            boundary::BOUNDARY_TOLERANCE_MM,
        ))
    };
    (inner, left_mm2)
}

/// The rings laid in the band of `region`, an area at a level,
/// between its own outline and `children`,
/// the areas of the level above inside it: the outlines of `region`
/// moved in by one spacing, two, and so on while any of the band is
/// left, each cut down to what is outside `children`. Innermost
/// first, and before them a touch at the middle of an area with nothing
/// above it. At most `most` rings; the second value is whether that
/// stopped it, or [`MAX_RINGS_PER_BAND`] steps did.
fn band_rings(
    region: &Region,
    children: &[Region],
    first: Option<Vec<Region>>,
    spacing_mm: f64,
    most: u64,
    lay: &mut dyn FnMut(&[Point], bool, bool) -> u64,
    touch: &mut dyn FnMut(Point),
) -> bool {
    let above = kept::Outline::of(children, NEST_SLACK_MM);
    let outside = |p: Point| above.as_ref().is_none_or(|outline| !outline.contains(p));
    let mut steps: Vec<Vec<Region>> = Vec::new();
    let mut current = match first {
        Some(first) => first,
        None => boundary::inset(std::slice::from_ref(region), spacing_mm),
    };
    let mut stopped = false;
    loop {
        if current.is_empty() {
            break;
        }
        if !children.is_empty() {
            let left = difference(&current, children, boundary::BOUNDARY_TOLERANCE_MM);
            if area_mm2(&left) <= MIN_BAND_MM2 {
                break;
            }
        }
        if u64::try_from(steps.len()).unwrap_or(u64::MAX) >= MAX_RINGS_PER_BAND {
            stopped = true;
            break;
        }
        let next = boundary::inset(&current, spacing_mm);
        steps.push(std::mem::replace(&mut current, next));
    }
    // The middle of what is left of a top or a flat: a ball leaves a
    // nib where its innermost ring is not small.
    if children.is_empty()
        && !stopped
        && let Some(innermost) = steps.last()
    {
        for area in innermost {
            let vertices = area.outer().polyline().vertices();
            if vertices.is_empty() {
                continue;
            }
            #[allow(clippy::cast_precision_loss, reason = "a count of corners")]
            let n = vertices.len() as f64;
            let sum = vertices
                .iter()
                .fold((0.0, 0.0), |(x, y), v| (x + v.point().x, y + v.point().y));
            let middle = Point::new(sum.0 / n, sum.1 / n);
            if area.contains_point(middle) {
                touch(middle);
            }
        }
    }
    let mut laid = 0_u64;
    'steps: for step in steps.iter().rev() {
        for area in step {
            for (contour, outer) in std::iter::once((area.outer(), true))
                .chain(area.holes().iter().map(|hole| (hole, false)))
            {
                let flat = contour.polyline().with_arcs_flattened(RING_FLATTEN_MM);
                let points: Vec<Point> = flat.vertices().iter().map(|v| v.point()).collect();
                for (piece, whole) in clipped(&points, true, &outside) {
                    // A short piece between two rings of the level
                    // above is within a spacing of both.
                    let length_mm: f64 = piece
                        .windows(2)
                        .map(|w| match w {
                            [a, b] => a.distance_to(*b),
                            _ => 0.0,
                        })
                        .sum();
                    if !whole && length_mm < spacing_mm {
                        continue;
                    }
                    if laid >= most {
                        stopped = true;
                        break 'steps;
                    }
                    laid = laid.saturating_add(lay(&piece, whole, outer));
                }
            }
        }
    }
    stopped
}

/// One step of a ring with the height its cutter needs over it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Leaf {
    pub a: Point,
    pub b: Point,
    /// `None` off the surface's area.
    pub z_mm: Option<f64>,
    /// Which straight stretch of the ring it is of.
    pub stretch: usize,
}

/// The rings as they are cut.
struct Rings<'s> {
    cut: Cut<'s>,
    allowed: Allowed<'s>,
    /// The rings already cut, by what they are.
    done: HashSet<(u64, u64)>,
    limits: Limits,
    pieces: Vec<Piece>,
}

impl Rings<'_> {
    /// The steps of the straight stretch from `a` to `b`, in order,
    /// each with the height the cutter needs anywhere on it: the drop
    /// along it with the stock to leave, and `bound_mm` at least. A
    /// stretch the bound alone holds up is one step; the rest are
    /// [`FOLLOW_STEP_MM`] long or less.
    fn leaves(
        &mut self,
        a: Point,
        b: Point,
        bound_mm: f64,
        stretch: usize,
        out: &mut Vec<Leaf>,
    ) -> Result<(), CamError> {
        let mut stack = vec![(a, b)];
        while let Some((p, q)) = stack.pop() {
            let length_mm = p.distance_to(q);
            let over = self.cut.probe.lifted_over_mm(p, q)?;
            let Some(z_mm) = over else {
                out.push(Leaf {
                    a: p,
                    b: q,
                    z_mm: None,
                    stretch,
                });
                continue;
            };
            if z_mm <= bound_mm || length_mm <= FOLLOW_STEP_MM {
                out.push(Leaf {
                    a: p,
                    b: q,
                    z_mm: Some(z_mm.max(bound_mm)),
                    stretch,
                });
            } else if length_mm > WHOLE_STRETCH_MM {
                let middle = lerp(p, q, 0.5);
                stack.push((middle, q));
                stack.push((p, middle));
            } else {
                // Short and held up by the surface: step by step.
                let steps = (length_mm / FOLLOW_STEP_MM).ceil().max(1.0);
                let mut from = p;
                let mut step = 1.0;
                while step <= steps {
                    let to = if step < steps {
                        lerp(p, q, step / steps)
                    } else {
                        q
                    };
                    step += 1.0;
                    let z_mm = self.cut.probe.lifted_over_mm(from, to)?;
                    out.push(Leaf {
                        a: from,
                        b: to,
                        z_mm: z_mm.map(|z| z.max(bound_mm)),
                        stretch,
                    });
                    from = to;
                }
            }
        }
        Ok(())
    }

    /// [`leaf_points`] on the surface the rings are cut on.
    fn points_of(&self, leaves: &[Leaf], wraps: bool) -> Vec<Point3> {
        leaf_points(self.cut.probe.surface, leaves, wraps)
    }

    /// Cuts `run`: its heights read, broken where the cutter would be
    /// in kept material, and each piece entered from where the tool is.
    fn cut_run(&mut self, run: &Run) -> Result<(), CamError> {
        let count = if run.closed {
            run.points.len()
        } else {
            run.points.len().saturating_sub(1)
        };
        let mut leaves: Vec<Leaf> = Vec::new();
        for index in 0..count {
            let (Some(&a), Some(&b)) = (
                run.points.get(index),
                run.points.get((index + 1) % run.points.len()),
            ) else {
                continue;
            };
            if a.distance_to(b) <= 1e-12 {
                continue;
            }
            self.leaves(a, b, run.bound_mm, index, &mut leaves)?;
        }
        if leaves.is_empty() {
            return Ok(());
        }
        // Broken where the cutter is over nothing of the surface's
        // area: a ring that is, starts after the break.
        let mut closed = run.closed;
        if let Some(gap) = leaves.iter().position(|leaf| leaf.z_mm.is_none()) {
            if closed {
                leaves.rotate_left(gap);
            }
            closed = false;
        }
        for group in leaves.split(|leaf| leaf.z_mm.is_none()) {
            if group.is_empty() {
                continue;
            }
            let mut points = self.points_of(group, closed);
            if closed {
                points.pop();
            }
            if points.len() < 2 {
                continue;
            }
            let pieces = self
                .cut
                .probe
                .surface
                .kept()
                .split_polyline(&points, closed, None);
            for piece in pieces {
                self.cut_piece(&piece.points, piece.closed, run)?;
            }
        }
        Ok(())
    }

    /// Cuts `points`, a piece of a ring with its heights (`closed`: a
    /// whole ring, entered at its point nearest the tool and cut round
    /// to it again), unless the very same piece has been cut.
    fn cut_piece(&mut self, points: &[Point3], closed: bool, run: &Run) -> Result<(), CamError> {
        if points.len() < 2 {
            return Ok(());
        }
        if !self.done.insert(key_of(points, closed)) {
            return Ok(());
        }
        let ordered = match (closed, self.cut.at) {
            (true, Some(at)) => entered_nearest(points, at.xy()),
            (true, None) => points
                .iter()
                .chain(points.first())
                .copied()
                .collect::<Vec<Point3>>(),
            (false, _) => points.to_vec(),
        };
        let Some((&first, rest)) = ordered.split_first() else {
            return Ok(());
        };
        let allowed = &self.allowed;
        let inside = |p: Point| allowed.holds(p, DOMAIN_SLACK_MM);
        // Where the tool already is, or a hair above it, it is not
        // moved: a move straight down by less than a program writes
        // would be written as no move at the plunge rate.
        let already = self.cut.at.is_some_and(|at| {
            (at.x - first.x).hypot(at.y - first.y) <= 1e-6
                && at.z >= first.z
                && at.z - first.z < UNWRITTEN_MM
        });
        if !already {
            self.cut.enter(&inside, first)?;
        }
        let first_move = self.cut.moves.len().saturating_sub(1);
        for &p in rest {
            self.cut.cut_to(p);
        }
        self.pieces.push(Piece {
            first: first_move,
            last: self.cut.moves.len().saturating_sub(1),
            closed,
            added: run.added,
            bound_mm: run.bound_mm,
        });
        let moves = u64::try_from(self.cut.moves.len()).unwrap_or(u64::MAX);
        if moves > self.limits.points {
            return Err(CamError::SurfaceTooFine {
                op: self.cut.probe.surface.op().clone(),
                what: "toolpath points",
                count: moves,
                limit: self.limits.points,
            });
        }
        Ok(())
    }

    /// Brings the tool to touch the surface at `p`, the middle of a top.
    fn touch(&mut self, p: Point, bound_mm: f64) -> Result<(), CamError> {
        let Some(z_mm) = self.cut.probe.required_mm(p)? else {
            return Ok(());
        };
        let to = Point3::new(p.x, p.y, z_mm.max(bound_mm));
        if !self.cut.probe.surface.kept().clear_at(to) {
            return Ok(());
        }
        let allowed = &self.allowed;
        let inside = |p: Point| allowed.holds(p, DOMAIN_SLACK_MM);
        self.cut.enter(&inside, to)
    }
}

/// `leaves`, a run of steps one after another with a height each,
/// as the points of the moves that cut it: each point as high as
/// the two steps it joins (`wraps`: the last step joins the first),
/// and at or above the floor there; then each straight stretch's
/// points merged ([`merged`]). The last point of a run that wraps
/// is its first again.
pub(super) fn leaf_points(surface: &Surface, leaves: &[Leaf], wraps: bool) -> Vec<Point3> {
    let height = |index: usize| leaves.get(index).and_then(|leaf| leaf.z_mm);
    let at = |p: Point, before: Option<f64>, after: Option<f64>| {
        let z_mm = match (before, after) {
            (Some(a), Some(b)) => a.max(b),
            (a, b) => a.or(b).unwrap_or(f64::NEG_INFINITY),
        };
        Point3::new(p.x, p.y, z_mm.max(surface.floor_at(p)))
    };
    let last = leaves.len().saturating_sub(1);
    let mut out: Vec<Point3> = Vec::new();
    let mut stretch: Vec<Point3> = Vec::new();
    for (index, leaf) in leaves.iter().enumerate() {
        if index == 0 {
            let before = if wraps { height(last) } else { None };
            stretch.push(at(leaf.a, before, leaf.z_mm));
        }
        let after = if index < last {
            height(index + 1)
        } else if wraps {
            height(0)
        } else {
            None
        };
        let end = at(leaf.b, leaf.z_mm, after);
        stretch.push(end);
        let turns = leaves
            .get(index + 1)
            .is_none_or(|next| next.stretch != leaf.stretch);
        if turns {
            let points = merged(&stretch);
            let skip = usize::from(!out.is_empty());
            out.extend(points.into_iter().skip(skip));
            stretch.clear();
            stretch.push(end);
        }
    }
    out
}

/// The ring `points` as the moves that cut it round from its point
/// nearest `from`, in plan, and back to it (upstream's
/// `rotateContourToNearestEntry`, which takes the nearest corner): the
/// nearest point of the ring itself, which on a straight move between
/// two corners is a point of that move, at the move's height there.
pub(super) fn entered_nearest(points: &[Point3], from: Point) -> Vec<Point3> {
    let mut best = (f64::INFINITY, 0_usize, 0.0_f64);
    for (index, (a, b)) in points.iter().zip(points.iter().cycle().skip(1)).enumerate() {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length_sq = dx * dx + dy * dy;
        let t = if length_sq > 0.0 {
            (((from.x - a.x) * dx + (from.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let gap_mm = (from.x - (a.x + dx * t)).hypot(from.y - (a.y + dy * t));
        if gap_mm < best.0 {
            best = (gap_mm, index, t);
        }
    }
    let (_, index, t) = best;
    let n = points.len();
    let (Some(&a), Some(&b)) = (points.get(index), points.get((index + 1) % n.max(1))) else {
        return points.to_vec();
    };
    let mut out = Vec::with_capacity(n + 2);
    // Within a hundredth of a corner the corner is the entry.
    let along_mm = (b.x - a.x).hypot(b.y - a.y);
    let first = if t * along_mm <= 0.01 {
        index
    } else if (1.0 - t) * along_mm <= 0.01 {
        index + 1
    } else {
        out.push(Point3::new(
            a.x + (b.x - a.x) * t,
            a.y + (b.y - a.y) * t,
            a.z + (b.z - a.z) * t,
        ));
        index + 1
    };
    out.extend(points.iter().cycle().skip(first % n).take(n).copied());
    if let Some(&start) = out.first() {
        out.push(start);
    }
    out
}

/// What a piece of a ring is, to tell it from another: its points to
/// [`SAME_RING_MM`], hashed twice.
fn key_of(points: &[Point3], closed: bool) -> (u64, u64) {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a coordinate in units of a ten-thousandth of a millimetre"
    )]
    let unit = |v: f64| (v / SAME_RING_MM).round() as i64;
    let mut first = std::collections::hash_map::DefaultHasher::new();
    let mut second = std::collections::hash_map::DefaultHasher::new();
    0x9e37_79b9_7f4a_7c15_u64.hash(&mut second);
    closed.hash(&mut first);
    points.len().hash(&mut second);
    for p in points {
        let cell = (unit(p.x), unit(p.y), unit(p.z));
        cell.hash(&mut first);
        cell.hash(&mut second);
    }
    (first.finish(), second.finish())
}

/// How a ring stands to its level, for a cutter.
///
/// A ring's tip is held no lower than `fall_mm` below its level:
/// `min(h(R), R)`, where the rim of a cutter no taller than it is wide
/// is at the level (a ball's equator, upstream's `ring.z − R`, and a
/// flat end's or a 90° V-bit's rim), and no more than upstream's fall
/// for a ball of the same radius for a cutter taller than it is wide (a
/// narrower V-bit, a tapered ball nose: its rim is 18.37 mm up), whose
/// rim at the level would put every ring beside a steep wall on the
/// floor, one ring for them all.
///
/// The ring stands where the cutter, its tip that far below the level,
/// clears what is above the level by the stand-off: each level's
/// section grown by the cutter's radius at its height above the tip.
/// Up to its fall that radius is `near_mm`; above it, to the rim, it
/// widens by `flank` for each millimetre up, a straight flank (a
/// V-bit's cone, and a tapered ball nose's, whose ball ends below its
/// radius and so below its fall); from the rim up it is the radius.
/// A cutter no taller than wide has no flank: its rings are its radius
/// out from every section, as they always were.
#[derive(Debug, Clone, Copy)]
struct Reach {
    fall_mm: f64,
    near_mm: f64,
    flank: f64,
}

impl Reach {
    fn of(tip: &Tip) -> Self {
        let radius_mm = tip.radius_mm();
        let rim_mm = tip.height_mm(radius_mm).unwrap_or(0.0);
        let fall_mm = rim_mm.min(radius_mm);
        if rim_mm - fall_mm <= EPS_MM {
            return Self {
                fall_mm,
                near_mm: radius_mm,
                flank: 0.0,
            };
        }
        // The radius at which the underside is `fall_mm` up: it never
        // falls as the radius grows.
        let (mut low, mut high) = (0.0_f64, radius_mm);
        for _ in 0..64 {
            let middle = 0.5 * (low + high);
            if tip.height_mm(middle).unwrap_or(rim_mm) < fall_mm {
                low = middle;
            } else {
                high = middle;
            }
        }
        Self {
            fall_mm,
            near_mm: low,
            flank: (radius_mm - low) / (rim_mm - fall_mm),
        }
    }
}

/// What is laid out to cut, in order.
enum Planned {
    Run(Run),
    /// A touch at the middle of a top, with its bound.
    Touch(Point, f64),
}

/// [`generate_within`], before a defect it finds names `op`.
#[allow(
    clippy::too_many_lines,
    reason = "one operation from its checks to its moves, in upstream's order"
)]
fn finish(
    project: &Project,
    op: &SurfaceFinishOp,
    limits: &Limits,
) -> Result<(Toolpath, Vec<Warning>, Vec<Piece>), CamError> {
    refuse_unbuilt(op)?;
    let setup = Setup::of(project, op)?;
    let step_down_mm = step_down_of(op, &setup)?;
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
        return Ok((Toolpath::default(), warnings, Vec::new()));
    }
    // A cut round a model that goes through the stock all the way
    // round frees it (`surface_frees_model`).
    warnings.extend(surface.frees());

    let radius_mm = setup.tip.radius_mm();
    let spacing_mm = setup.spacing_mm;
    let stock = &project.stock;
    let on_stock = Rect {
        min: Point::new(radius_mm, radius_mm),
        max: Point::new(stock.width_mm - radius_mm, stock.height_mm - radius_mm),
    };
    let nowhere = || CamError::SurfaceEmptyBoundary { op: op.id.clone() };
    if !(on_stock.max.x > on_stock.min.x && on_stock.max.y > on_stock.min.y) {
        return Err(nowhere());
    }

    // The surface the cutter is dropped on, and the slope range on its
    // own grid, as a Parallel finish makes them.
    let asked_mm = setup.asked_cell_mm();
    let cell_mm = super::limited_cell_mm(surface.area(), asked_mm);
    let mut sloped_on = None;
    if let Some(range) = range {
        let (grid, reduced) = surface.grid(asked_mm)?;
        let slope = surface.slope_domain_on(&grid, range)?;
        if slope.is_empty() {
            warnings.extend(reduced);
            warnings.push(Warning::SurfaceSlopeEmpty {
                op: op.id.clone(),
                slope_min_deg: range.min_deg(),
                slope_max_deg: range.max_deg(),
            });
            return Ok((Toolpath::default(), warnings, Vec::new()));
        }
        sloped_on = Some((slope, grid, reduced));
    }
    let (fine, reduced) = match &sloped_on {
        Some((_, grid, reduced)) => (Refined::new(&surface, grid), reduced.clone()),
        None => surface.refined(asked_mm)?,
    };
    warnings.extend(reduced);
    let slope = sloped_on.as_ref().map(|(slope, ..)| slope);

    // 1: the levels.
    let top_mm = surface.model_top_z_mm().min(surface.stock_top_z_mm());
    let floor_mm = surface.floor_z_mm();
    let too_many = |levels: usize| CamError::SurfaceTooManyLevels {
        op: op.id.clone(),
        levels,
        limit: limits.levels,
    };
    let flats = flats_mm(&surface, radius_mm);
    let heights =
        levels(top_mm, floor_mm, step_down_mm, &flats).map_err(|refused| match refused {
            LevelsRefused::Step => CamError::InvalidStepDown {
                op: op.id.clone(),
                step_down_mm,
            },
            LevelsRefused::TooMany(levels) => too_many(levels),
        })?;
    if heights.len() > limits.levels {
        return Err(too_many(heights.len()));
    }

    // 2: each level's area, from every section down to it.
    let offset_mm = radius_mm + op.leave_mm + stand_off_mm(fine.fine_cell_mm());
    let reach = Reach::of(&setup.tip);
    let (sections, _) = surface.sections(asked_mm)?;
    // A model's own top is cut a hair under it, where it still has a
    // section.
    let top_hair_mm = ((surface.model_top_z_mm() - lowest_mm).abs() * 4e-6).max(4e-6);
    let mut shadow: Vec<Region> = Vec::new();
    // What the flank above the ring's tip must clear, before the
    // cutter's radius at its fall is added ([`Reach`]).
    let mut swept: Vec<Region> = Vec::new();
    let mut areas: Vec<Vec<Region>> = Vec::with_capacity(heights.len());
    for (index, &z_mm) in heights.iter().enumerate() {
        let at_mm = if index == 0 { z_mm - top_hair_mm } else { z_mm };
        let section = sections.at(at_mm, THINNING_MM, WATERLINE_SECTION_BUDGET)?;
        for warning in section.warnings {
            if !warnings.contains(&warning) {
                warnings.push(warning);
            }
        }
        if !section.regions.is_empty() {
            shadow = if shadow.is_empty() {
                section.regions
            } else {
                union(&shadow, &section.regions, boundary::BOUNDARY_TOLERANCE_MM)
            };
        }
        let area = if reach.flank > 0.0 {
            let rise_mm = index
                .checked_sub(1)
                .and_then(|above| heights.get(above))
                .map_or(0.0, |above_mm| above_mm - z_mm);
            swept = if swept.is_empty() {
                shadow.clone()
            } else {
                let widened = union(
                    &boundary::grown(&swept, rise_mm * reach.flank),
                    &shadow,
                    boundary::BOUNDARY_TOLERANCE_MM,
                );
                intersection(
                    &widened,
                    &boundary::grown(&shadow, radius_mm - reach.near_mm),
                    boundary::BOUNDARY_TOLERANCE_MM,
                )
            };
            boundary::grown(&swept, offset_mm - radius_mm + reach.near_mm)
        } else {
            boundary::grown(&shadow, offset_mm)
        };
        let rings: usize = area.iter().map(|r| 1 + r.holes().len()).sum();
        if rings > limits.rings_per_level {
            return Err(CamError::SurfaceTooFine {
                op: op.id.clone(),
                what: "rings at one level",
                count: u64::try_from(rings).unwrap_or(u64::MAX),
                limit: u64::try_from(limits.rings_per_level).unwrap_or(u64::MAX),
            });
        }
        areas.push(area);
    }
    let nodes = tree(areas);
    let order = cutting_order(&nodes);
    let children_of = |node: &Node| -> Vec<Region> {
        node.children
            .iter()
            .filter_map(|&child| nodes.get(child))
            .map(|child| child.region.clone())
            .collect()
    };
    let bound_of = |node: &Node| {
        heights
            .get(node.level)
            .map_or(floor_mm, |z| z - reach.fall_mm)
    };
    // Functional 144: rings are added on flats and at the model's tops
    // whether or not *Adaptive* is on; only the bands between levels are
    // Adaptive's. A top is an area with nothing of the level above
    // inside it; a flat's area is one at a flat's own height.
    let filled = |node: &Node| {
        op.adaptive
            || node.children.is_empty()
            || heights.get(node.level).is_some_and(|z_mm| {
                flats
                    .iter()
                    .any(|flat_mm| (flat_mm - z_mm).abs() <= FLAT_LEVEL_MM)
            })
    };

    // 3: the levels' own rings, where they may be cut.
    let allowed = Allowed {
        surface: &surface,
        on_stock,
        slope,
    };
    let mut level_runs: Vec<Vec<Run>> = Vec::with_capacity(nodes.len());
    let mut level_length_mm = 0.0_f64;
    for node in &nodes {
        let mut runs = Vec::new();
        for (contour, outer) in std::iter::once((node.region.outer(), true))
            .chain(node.region.holes().iter().map(|hole| (hole, false)))
        {
            let points = ring_points(contour, outer, op.direction);
            runs.extend(allowed.runs(&points, true, bound_of(node), false));
        }
        level_length_mm += runs.iter().map(Run::length_mm).sum::<f64>();
        level_runs.push(runs);
    }
    let too_fine = |what, count| CamError::SurfaceTooFine {
        op: op.id.clone(),
        what,
        count,
        limit: match what {
            "heights along its rings" => limits.heights,
            _ => MAX_CELL_READS,
        },
    };
    let level_heights = count_of((level_length_mm / FOLLOW_STEP_MM).ceil());
    if level_heights > limits.heights {
        return Err(too_fine("heights along its rings", level_heights));
    }

    // The rings added between levels: how much there is to fill, and
    // the spacing that fits it in what the levels' rings leave.
    let mut firsts: Vec<Option<Vec<Region>>> = vec![None; nodes.len()];
    let mut added_spacing_mm = spacing_mm;
    {
        let mut asked_length_mm = 0.0_f64;
        for (id, node) in nodes.iter().enumerate().filter(|(_, node)| filled(node)) {
            let (inner, left_mm2) = first_step(&node.region, &children_of(node), spacing_mm);
            if left_mm2 > MIN_BAND_MM2 {
                asked_length_mm += left_mm2 / spacing_mm;
            }
            if let Some(first) = firsts.get_mut(id) {
                *first = Some(inner);
            }
        }
        #[allow(clippy::cast_precision_loss, reason = "a count of heights")]
        let left_mm = (limits.heights - level_heights) as f64 * FOLLOW_STEP_MM;
        if asked_length_mm > left_mm {
            added_spacing_mm = spacing_mm * asked_length_mm / left_mm.max(FOLLOW_STEP_MM);
            warnings.push(Warning::SurfaceRefinementCoarsened {
                op: op.id.clone(),
                requested_mm: spacing_mm,
                effective_mm: added_spacing_mm,
            });
            firsts = vec![None; nodes.len()];
        }
    }

    // 4: laid out in cutting order.
    let mut planned: Vec<Planned> = Vec::new();
    let mut added_rings = 0_u64;
    let mut truncated = false;
    let mut level_runs: Vec<Option<Vec<Run>>> = level_runs.into_iter().map(Some).collect();
    for &id in &order {
        let Some(node) = nodes.get(id) else {
            continue;
        };
        if filled(node) && !truncated {
            let bound_mm = bound_of(node);
            let mut touches: Vec<Point> = Vec::new();
            let mut runs: Vec<Run> = Vec::new();
            let left = limits.refinement_rings.saturating_sub(added_rings);
            let mut laid_here = 0_u64;
            let stopped = band_rings(
                &node.region,
                &children_of(node),
                firsts.get_mut(id).and_then(Option::take),
                added_spacing_mm,
                left,
                &mut |points, whole, outer| {
                    let wound = if whole {
                        let mut points = points.to_vec();
                        let doubled: f64 = points
                            .iter()
                            .zip(points.iter().cycle().skip(1))
                            .map(|(a, b)| a.x * b.y - b.x * a.y)
                            .sum();
                        let want_ccw = outer == (op.direction != FinishDirection::Climb);
                        if (doubled > 0.0) != want_ccw {
                            points.reverse();
                        }
                        points
                    } else if op.direction == FinishDirection::Climb {
                        points.iter().rev().copied().collect()
                    } else {
                        points.to_vec()
                    };
                    runs.extend(allowed.runs(&wound, whole, bound_mm, true));
                    laid_here += 1;
                    1
                },
                &mut |p| touches.push(p),
            );
            added_rings = added_rings.saturating_add(laid_here);
            if stopped || added_rings >= limits.refinement_rings {
                truncated = true;
                warnings.push(Warning::SurfaceRefinementTruncated {
                    op: op.id.clone(),
                    rings: added_rings,
                });
            }
            planned.extend(
                touches
                    .into_iter()
                    .filter(|&p| {
                        allowed.holds(p, 0.0) && slope.is_none_or(|slope| slope.contains(p))
                    })
                    .map(|p| Planned::Touch(p, bound_mm)),
            );
            planned.extend(runs.into_iter().map(Planned::Run));
        }
        if let Some(runs) = level_runs.get_mut(id).and_then(Option::take) {
            planned.extend(runs.into_iter().map(Planned::Run));
        }
    }

    // What following them will cost, before any of it is spent.
    let length_mm: f64 = planned
        .iter()
        .map(|p| match p {
            Planned::Run(run) => run.length_mm(),
            Planned::Touch(..) => 0.0,
        })
        .sum();
    let reads = count_of((length_mm / FOLLOW_STEP_MM).ceil());
    if reads > limits.heights {
        return Err(too_fine("heights along its rings", reads));
    }
    if planned.is_empty() {
        // Rings there are, and none where the cutter may be.
        if let Some(range) = range {
            warnings.push(Warning::SurfaceSlopeEmpty {
                op: op.id.clone(),
                slope_min_deg: range.min_deg(),
                slope_max_deg: range.max_deg(),
            });
            return Ok((Toolpath::default(), warnings, Vec::new()));
        }
        return Err(nowhere());
    }
    let cells_a_read = count_of((2.0 * (radius_mm + cell_mm) / cell_mm).ceil() + 1.0)
        .saturating_pow(2)
        .max(1);
    let cells = reads.saturating_mul(cells_a_read);
    if cells > MAX_CELL_READS {
        return Err(too_fine("surface samples", cells));
    }

    // 5: cut.
    let safe_z_mm = setup.thickness_mm + op.safe_z_mm;
    let mut rings = Rings {
        cut: Cut {
            probe: Probe {
                surface: &surface,
                fine,
                models: None,
                leave_mm: op.leave_mm,
                cells_a_read,
                cells_left: MAX_CELL_READS,
            },
            rates: setup.rates,
            safe_z_mm,
            cell_mm,
            spacing_mm: added_spacing_mm,
            slope,
            moves: Vec::new(),
            at: None,
            lowest_mm: f64::INFINITY,
        },
        allowed: Allowed {
            surface: &surface,
            on_stock,
            slope,
        },
        done: HashSet::new(),
        limits: *limits,
        pieces: Vec::new(),
    };
    for item in &planned {
        match item {
            Planned::Run(run) => rings.cut_run(run)?,
            Planned::Touch(p, bound_mm) => rings.touch(*p, *bound_mm)?,
        }
    }
    rings.cut.retract();

    let lowest_cut_mm = rings.cut.lowest_mm;
    let pieces = rings.pieces;
    let toolpath = Toolpath {
        moves: rings.cut.moves,
    };
    if toolpath.moves.is_empty() {
        // Every ring was in kept material.
        warnings.push(Warning::SurfaceNoDepth {
            op: op.id.clone(),
            floor_z_mm: floor_mm,
            top_z_mm: top_mm,
        });
        return Ok((toolpath, warnings, pieces));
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
    let ctx = OpContext::new(
        project,
        &op.id,
        setup.tool,
        setup.rates,
        setup.thickness_mm,
        op.safe_z_mm,
    );
    ctx.check_on_stock(&toolpath, radius_mm)?;
    Ok((toolpath, warnings, pieces))
}

#[cfg(test)]
pub(super) mod tests;
