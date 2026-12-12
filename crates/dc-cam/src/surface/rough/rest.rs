// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Rest roughing (`docs/specs/phase-7/rest-rough.md`, capabilities 224
//! to 232 and S37; `rest-rough-design.md`): a Surface Rough with
//! `rest_of` cuts, level by level, only what the rough it names could
//! not reach, with its own smaller tool.
//!
//! The rough it rests on is read from the project, its tool and its
//! leaves, never its toolpath (S14). Its chain's first rough gives the
//! levels `z_k`; the rough it names gives, at each, its area `L_k`,
//! and what it left there is `L_k` less its opening by its tool's
//! radius and radial leave ([`crate::pocket::rest::left_by`]). The rest
//! cuts each `z_k` and levels of its own step-down between them; at a
//! level of band `k` its tool centers are its own level's, kept within
//! its radius of what was left ([`crate::pocket::level`], as a rest
//! Pocket's).
//!
//! **S37.** Every move below the stock top is fed, inside the rest's
//! own areas: a link that would leave what it cuts at a level goes to
//! safe Z, every inlet's first level is entered from safe Z, and a
//! later level of an inlet from the level above, inside what that
//! level cleared. [`check_moves`] holds the toolpath to it.
//!
//! Y-up: everything here is areas, distances and heights.

use super::{
    CutLevel, LINK_STEPOVERS, LevelArea, LevelsRefused, MAX_LEVELS, RoughLevel, Setup, Terrace,
    Z_TOLERANCE_MM, check_level, level_areas_at, levels_for, limit_descents, nearest_first, nested,
    parts_of, push_once, shape_of, terraces_plain, whole_of,
};
use crate::block::CutBlock;
use crate::context::OpContext;
use crate::entry::EntryWarnings;
use crate::error::{CamError, ShapeRef};
use crate::pocket::level::{Level, LevelSettings, cut_level, plan_level, rest_centres};
use crate::pocket::rings::{WallRings, inset_region};
use crate::sequence::{SequenceInput, sequence};
use crate::surface::Surface;
use crate::surface::boundary::{self, BOUNDARY_TOLERANCE_MM};
use crate::toolpath::{Move, MoveKind, Toolpath};
use crate::warning::Warning;
use dc_geometry::{EPS_MM, Point, Point3, Region, area_mm2, difference, nearest_point, union};
use dc_project::{Operation, OperationId, Project, SurfaceOrder, SurfaceRoughOp};

/// A rest-center region at a level that holds no disc of this part of
/// the tool's diameter in radius is a slot: an inlet narrower than 1.1
/// times the tool (capability 227).
const SLOT_FRACTION: f64 = 0.05;

/// How much nearer the models the rough rested on is taken to reach
/// than its tool and radial leave allow, mm. The ring round a model is
/// exactly as wide as that rough's cutter and leave (and a thousandth),
/// so its centers' place in it is a line, which an inset by the whole
/// leaves nothing of: the reach is that much short, and the skin it
/// leaves along every wall is opened away ([`OPENING_MM`]).
const REACH_SHORT_MM: f64 = 0.01;

/// What is left is opened by this, mm: a skin thinner than twice it
/// along a reached wall, where the reach was taken short, is not left.
const OPENING_MM: f64 = 0.02;

/// How far apart, at most, the points a link is checked at are, mm.
const LINK_STEP_MM: f64 = 0.5;

/// The rough `op` names in `rest_of`, read as validation requires: an
/// enabled Surface Rough before `op` in the list (every one, for an
/// `op` not in the project), with the same targets, on the same side.
///
/// # Errors
///
/// [`CamError::SurfaceRestOfInvalid`] otherwise.
fn earlier_rough(
    project: &Project,
    op: &SurfaceRoughOp,
    rest_of: &OperationId,
) -> Result<SurfaceRoughOp, CamError> {
    let index = project
        .operations
        .iter()
        .position(|o| o.id() == &op.id)
        .unwrap_or(project.operations.len());
    match project
        .operations
        .iter()
        .take(index)
        .find(|o| o.id() == rest_of)
    {
        Some(Operation::SurfaceRough(rough))
            if rough.enabled && rough.targets == op.targets && rough.face == op.face =>
        {
            Ok(rough.clone())
        }
        _ => Err(CamError::SurfaceRestOfInvalid {
            op: op.id.clone(),
            rest_of: rest_of.clone(),
        }),
    }
}

/// The roughs `op` rests on, the first of its chain first and the one it
/// names last; empty when it rests on none. Every link is earlier than
/// the one before, so the chain ends.
///
/// # Errors
///
/// [`CamError::SurfaceRestOfInvalid`] for a link that is not an earlier
/// enabled Surface Rough of the same targets and side.
pub(super) fn chain_of(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<Vec<SurfaceRoughOp>, CamError> {
    let mut chain = Vec::new();
    let mut at = op.clone();
    while let Some(rest_of) = at.rest_of.clone() {
        let reference = earlier_rough(project, &at, &rest_of)?;
        chain.push(reference.clone());
        at = reference;
    }
    chain.reverse();
    Ok(chain)
}

/// The first rough of `op`'s chain, or `op` when it rests on none: what
/// a cleanup after it reads the levels and leaves of (capability 232).
///
/// # Errors
///
/// As [`chain_of`].
pub(in crate::surface) fn root_of(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<SurfaceRoughOp, CamError> {
    Ok(chain_of(project, op)?
        .into_iter()
        .next()
        .unwrap_or_else(|| op.clone()))
}

/// The levels of a rest rough (capability 226), highest first, each with
/// its band, the index in `root` of the level at or below it: every one
/// of `root`, the first rough's levels, and between each and the one
/// above it (`top_mm`, the stock top, above the first) the fewest evenly
/// spaced levels that make no step taller than `step_down_mm`.
///
/// # Errors
///
/// [`LevelsRefused::Step`] for a step that is not a positive size and
/// [`LevelsRefused::TooMany`] for more than [`MAX_LEVELS`] levels.
pub(super) fn rest_levels(
    root: &[RoughLevel],
    top_mm: f64,
    step_down_mm: f64,
) -> Result<Vec<(RoughLevel, usize)>, LevelsRefused> {
    if !(step_down_mm.is_finite() && step_down_mm > 0.0) {
        return Err(LevelsRefused::Step);
    }
    let mut out: Vec<(RoughLevel, usize)> = Vec::new();
    let mut above_mm = top_mm;
    for (band, level) in root.iter().enumerate() {
        let gap_mm = (above_mm - level.z_mm).max(0.0);
        let steps = (gap_mm / step_down_mm - 1e-9).ceil().max(1.0);
        #[allow(clippy::cast_precision_loss, reason = "a small constant")]
        let most = MAX_LEVELS as f64;
        if !steps.is_finite() || steps + out.len() as f64 > most {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "positive, and a count too large to hold is said as the largest"
            )]
            let levels = (steps + out.len() as f64).min(usize::MAX as f64) as usize;
            return Err(LevelsRefused::TooMany(levels));
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole number from 1 to MAX_LEVELS"
        )]
        let steps = steps as usize;
        for i in 1..steps {
            #[allow(clippy::cast_precision_loss, reason = "a small count")]
            let z_mm = above_mm - gap_mm * i as f64 / steps as f64;
            out.push((RoughLevel { z_mm, flat: false }, band));
        }
        out.push((*level, band));
        above_mm = level.z_mm;
    }
    Ok(out)
}

/// One part of a rest rough before it is cut.
struct RestPart {
    /// The part: the rest rough with this part's targets.
    part: SurfaceRoughOp,
    /// Its surface.
    surface: Surface,
    /// Its levels, highest first, each with its area and its band.
    levels: Vec<(LevelArea, usize)>,
    /// What the rough it names left at each of the first rough's levels,
    /// by band; empty when only the levels were asked for.
    left: Vec<Vec<Region>>,
}

/// `rough` with the targets of `part`.
fn with_targets(rough: &SurfaceRoughOp, part: &SurfaceRoughOp) -> SurfaceRoughOp {
    SurfaceRoughOp {
        targets: part.targets.clone(),
        ..rough.clone()
    }
}

/// The parts of rest rough `op` (cut with `setup`) on `chain`, its
/// roughs from the first to the one it names, with what the last left
/// when `with_left`. A part whose floor, or whose first rough's floor,
/// leaves nothing is left out; its surface's warnings go to `warnings`.
fn rest_parts(
    setup: &Setup<'_>,
    op: &SurfaceRoughOp,
    chain: &[SurfaceRoughOp],
    with_left: bool,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<RestPart>, CamError> {
    let project = setup.project;
    let (Some(root), Some(reference)) = (chain.first(), chain.last()) else {
        return Err(CamError::internal("a rest rough with no rough to rest on"));
    };
    let root_setup = Setup::of(project, root)?;
    let reference_setup = Setup::of(project, reference)?;
    let parts = parts_of(op);
    let whole = whole_of(project, op, &parts)?;
    let reference_whole = whole_of(project, reference, &parts)?;
    let reach_mm = reference_setup.radius_mm + reference.leave_radial_mm;
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let surface = Surface::of_rough(project, &part)?;
        if !surface.warnings().is_empty() {
            for warning in surface.warnings() {
                push_once(warnings, warning.clone());
            }
            continue;
        }
        let root_part = with_targets(root, &part);
        let root_surface = Surface::of_rough(project, &root_part)?;
        if !root_surface.warnings().is_empty() {
            continue;
        }
        let root_levels = levels_for(&root_setup, &root_surface, &root_part)?;
        let left = if with_left {
            let reference_part = with_targets(reference, &part);
            let reference_surface = Surface::of_rough(project, &reference_part)?;
            let areas = level_areas_at(
                &reference_setup,
                &reference_surface,
                reference_whole.as_ref(),
                &reference_part,
                root_levels.clone(),
            )?;
            areas
                .iter()
                .map(|area| left_of(&area.clearable, reach_mm))
                .collect()
        } else {
            Vec::new()
        };
        let floor_mm = surface.floor_z_mm();
        let levels: Vec<(RoughLevel, usize)> =
            rest_levels(&root_levels, surface.stock_top_z_mm(), setup.step_down_mm)
                .map_err(|refused| match refused {
                    LevelsRefused::Step => CamError::InvalidStepDown {
                        op: part.id.clone(),
                        step_down_mm: setup.step_down_mm,
                    },
                    LevelsRefused::TooMany(levels) => CamError::SurfaceTooManyLevels {
                        op: part.id.clone(),
                        levels,
                        limit: MAX_LEVELS,
                    },
                })?
                .into_iter()
                .filter(|(level, _)| level.z_mm >= floor_mm - Z_TOLERANCE_MM)
                .collect();
        let bands: Vec<usize> = levels.iter().map(|(_, band)| *band).collect();
        let areas = level_areas_at(
            setup,
            &surface,
            whole.as_ref(),
            &part,
            levels.into_iter().map(|(level, _)| level).collect(),
        )?;
        out.push(RestPart {
            part,
            surface,
            levels: areas.into_iter().zip(bands).collect(),
            left,
        });
    }
    Ok(out)
}

/// What a rough whose cutter and radial leave reach `reach_mm` leaves of
/// its level's area `clearable` (capability 226): the area less its
/// opening by `reach_mm` ([`REACH_SHORT_MM`] short), opened by
/// [`OPENING_MM`] so no skin along a reached wall is left.
fn left_of(clearable: &[Region], reach_mm: f64) -> Vec<Region> {
    if clearable.is_empty() {
        return Vec::new();
    }
    let by_mm = (reach_mm - REACH_SHORT_MM).max(0.0);
    let reached = boundary::grown(&boundary::inset(clearable, by_mm), by_mm);
    let raw = if reached.is_empty() {
        clearable.to_vec()
    } else {
        difference(clearable, &reached, BOUNDARY_TOLERANCE_MM)
    };
    if raw.is_empty() {
        return raw;
    }
    boundary::grown(&boundary::inset(&raw, OPENING_MM), OPENING_MM)
}

/// Whether a rest-center region holds a part narrower than twice
/// `half_mm` over a length of at least `length_mm`: what is left of it
/// once opened by `half_mm` is at least `half_mm · length_mm` smaller.
fn has_slot(region: &Region, half_mm: f64, length_mm: f64) -> bool {
    let one = std::slice::from_ref(region);
    let opened = boundary::grown(&boundary::inset(one, half_mm), half_mm);
    let thin = if opened.is_empty() {
        one.to_vec()
    } else {
        difference(one, &opened, BOUNDARY_TOLERANCE_MM)
    };
    area_mm2(&thin) >= half_mm * length_mm
}

/// The rest centers of one level: its area nested, each region's tool
/// centers kept within the radius of `left` as [`plan_level`] keeps
/// them ([`rest_centres`]).
fn centres_at(
    setup: &Setup<'_>,
    part: &SurfaceRoughOp,
    shape: &ShapeRef,
    clearable: &[Region],
    left: &[Region],
) -> Result<Vec<Region>, CamError> {
    if clearable.is_empty() || left.is_empty() {
        return Ok(Vec::new());
    }
    let (regions, _) = nested(clearable, shape)?;
    let mut out = Vec::new();
    for region in &regions {
        let own = inset_region(
            region,
            setup.radius_mm + part.leave_radial_mm,
            setup.tolerance_mm,
        );
        if own.is_empty() {
            continue;
        }
        let (centres, _) = rest_centres(region, &own, left, setup.radius_mm, setup.tolerance_mm);
        out.extend(centres);
    }
    Ok(out)
}

/// Where a rest rough's tool center may be at one of its levels (S37):
/// what [`surface_rest_centres`] gives.
#[derive(Debug, Clone, PartialEq)]
pub struct RestCentres {
    /// The level, mm above the stock bottom.
    pub z_mm: f64,
    /// The tool-center regions its cuts at the level keep to: within its
    /// radius of what the rough it rests on left, inside its own area.
    pub centres: Vec<Region>,
}

/// Where Surface Rough `op`'s tool center may be at each of its levels,
/// from the project alone, as its generator plans them; `None` for a
/// rough that rests on none. `dc-gcode`'s safety pass holds a rest
/// rough's program to these (S37). With several parts, each part's
/// levels in turn.
///
/// # Errors
///
/// As [`super::super::generate_surface_rough`].
pub fn surface_rest_centres(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<Option<Vec<RestCentres>>, CamError> {
    if op.rest_of.is_none() {
        return Ok(None);
    }
    let centres = || -> Result<Vec<RestCentres>, CamError> {
        Ok(parts_centres(project, op)?
            .into_iter()
            .flat_map(|(_, levels)| levels)
            .collect())
    };
    centres().map(Some).map_err(|e| e.for_op(&op.id))
}

/// One part's rest centers, by level, with the part's first target.
type PartCentres = (Option<dc_project::InstanceId>, Vec<RestCentres>);

/// [`surface_rest_centres`] part by part, each with its first target.
fn parts_centres(project: &Project, op: &SurfaceRoughOp) -> Result<Vec<PartCentres>, CamError> {
    let chain = chain_of(project, op)?;
    let setup = Setup::of(project, op)?;
    let mut warnings = Vec::new();
    let mut out = Vec::new();
    for part in rest_parts(&setup, op, &chain, true, &mut warnings)? {
        let shape = shape_of(project, &part.part)?;
        let mut levels = Vec::with_capacity(part.levels.len());
        for (area, band) in &part.levels {
            let left = part.left.get(*band).map_or(&[][..], Vec::as_slice);
            levels.push(RestCentres {
                z_mm: area.level.z_mm,
                centres: centres_at(&setup, &part.part, &shape, &area.clearable, left)?,
            });
        }
        out.push((part.part.targets.first().cloned(), levels));
    }
    Ok(out)
}

/// The areas of rest rough `op` at its own levels, for the safety pass
/// ([`super::surface_rough_areas`]).
pub(super) fn areas(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<Vec<super::RoughArea>, CamError> {
    let chain = chain_of(project, op)?;
    let setup = Setup::of(project, op)?;
    let mut warnings = Vec::new();
    let mut all = Vec::new();
    for part in rest_parts(&setup, op, &chain, false, &mut warnings)? {
        let shape = shape_of(project, &part.part)?;
        for (area, _) in part.levels {
            if area.clearable.is_empty() {
                continue;
            }
            let (regions, _) = nested(&area.clearable, &shape)?;
            all.push(super::RoughArea {
                z_mm: area.level.z_mm,
                regions,
                bounds: area.bounds,
            });
        }
    }
    Ok(all)
}

/// The terraces a cleanup after rest rough `op` cleans (capability 232):
/// its chain's first rough's, each with what every rest of the chain, `op`
/// among them, reached at that level and its clearance.
///
/// # Errors
///
/// As [`surface_rest_centres`].
pub(super) fn terraces(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<(Vec<Vec<Terrace>>, f64), CamError> {
    let chain = chain_of(project, op)?;
    let Some(root) = chain.first() else {
        return terraces_plain(project, op);
    };
    let (mut parts, radius_mm) = terraces_plain(project, root)?;
    let root_parts = parts_of(root);
    let rests = chain.iter().skip(1).chain(std::iter::once(op));
    for rest in rests {
        let setup = Setup::of(project, rest)?;
        let clear_mm = setup.radius_mm + rest.leave_radial_mm;
        for (first, levels) in parts_centres(project, rest)? {
            // The root's part of the same first target; with one part,
            // the only one.
            let index = if parts.len() == 1 {
                Some(0)
            } else {
                root_parts
                    .iter()
                    .position(|p| p.targets.first() == first.as_ref())
            };
            let Some(terraces) = index.and_then(|i| parts.get_mut(i)) else {
                continue;
            };
            for terrace in terraces.iter_mut() {
                if let Some(level) = levels
                    .iter()
                    .find(|l| (l.z_mm - terrace.z_mm).abs() <= Z_TOLERANCE_MM)
                    && !level.centres.is_empty()
                {
                    terrace.reached.push((level.centres.clone(), clear_mm));
                }
            }
        }
    }
    Ok((parts, radius_mm))
}

/// One level of a part as it was cut.
struct RestLevel {
    z_mm: f64,
    centres: Vec<Region>,
    blocks: Vec<CutBlock>,
}

/// Whether `p` is in one of `regions`, or within `tolerance_mm` of one's
/// edge.
fn near_regions(regions: &[Region], p: Point, tolerance_mm: f64) -> bool {
    regions.iter().any(|region| {
        region.contains_point(p)
            || std::iter::once(region.outer())
                .chain(region.holes())
                .filter_map(|c| nearest_point(c.polyline(), p))
                .any(|n| n.gap_mm <= tolerance_mm)
    })
}

/// Whether the straight line from `from` to `to` lies in `regions`, read
/// at both ends and every [`LINK_STEP_MM`] or less between.
fn line_inside(regions: &[Region], from: Point, to: Point, tolerance_mm: f64) -> bool {
    let length_mm = from.distance_to(to);
    let steps = (length_mm / LINK_STEP_MM).ceil().max(1.0);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a short link's few steps"
    )]
    let steps = steps.min(10_000.0) as u32;
    (0..=steps).all(|k| {
        let t = f64::from(k) / f64::from(steps);
        let p = Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        near_regions(regions, p, tolerance_mm)
    })
}

/// Whether the straight line from `from` to `to` lies in `regions`
/// exactly, as a link that stays down must (S24, S37): it crosses no
/// edge of theirs (an edge it runs along or touches is no crossing),
/// every point of it at both ends and every [`LINK_STEP_MM`] between is
/// in one or on its edge, and so is the middle of every stretch between
/// two corners of an edge it touches (a chord across a bay touches the
/// edge only at its ends). Arcs are read as chords `tolerance_mm` from
/// them, inside the region where it is convex: a line that only grazes
/// past a chord's arc is refused, never let through.
fn line_within(regions: &[Region], from: Point, to: Point, tolerance_mm: f64) -> bool {
    if !line_inside(regions, from, to, 1e-6) {
        return false;
    }
    let cross = |o: f64| {
        if o > 1e-12 {
            1
        } else if o < -1e-12 {
            -1
        } else {
            0
        }
    };
    let side =
        |a: Point, b: Point, p: Point| cross((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x));
    let link = Point::new(to.x - from.x, to.y - from.y);
    let length_sq = link.x * link.x + link.y * link.y;
    let at = |t: f64| Point::new(from.x + link.x * t, from.y + link.y * t);
    // Where along the line, 0 to 1, it touches an edge's corner: between
    // two of them it is wholly inside or wholly outside.
    let mut touches = vec![0.0, 1.0];
    for contour in regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
    {
        let flat = contour.polyline().with_arcs_flattened(tolerance_mm / 4.0);
        let points: Vec<Point> = flat.vertices().iter().map(|v| v.point()).collect();
        let n = points.len();
        for i in 0..n {
            let (Some(&a), Some(&b)) = (points.get(i), points.get((i + 1) % n)) else {
                continue;
            };
            // A proper crossing: each segment's ends strictly on either
            // side of the other's line.
            let (s1, s2) = (side(from, to, a), side(from, to, b));
            let (s3, s4) = (side(a, b, from), side(a, b, to));
            if s1 * s2 < 0 && s3 * s4 < 0 {
                return false;
            }
            if length_sq > EPS_MM * EPS_MM {
                let t = ((a.x - from.x) * link.x + (a.y - from.y) * link.y) / length_sq;
                if t > 0.0 && t < 1.0 && at(t).distance_to(a) <= 1e-6 {
                    touches.push(t);
                }
            }
        }
    }
    touches.sort_by(f64::total_cmp);
    touches
        .windows(2)
        .all(|w| matches!(w, [t0, t1] if near_regions(regions, at((t0 + t1) / 2.0), 1e-6)))
}

/// The index of the inlet of `inlets` that holds `p`, or the nearest.
fn inlet_of(inlets: &[Region], p: Point) -> usize {
    if let Some(index) = inlets.iter().position(|r| r.contains_point(p)) {
        return index;
    }
    let gap =
        |r: &Region| nearest_point(r.outer().polyline(), p).map_or(f64::INFINITY, |n| n.gap_mm);
    crate::sequence::nearest_of(inlets.iter().enumerate().map(|(i, r)| (i, gap(r)))).unwrap_or(0)
}

/// Makes `block`, the first of an inlet's level, start from where the
/// tool ended the level above, `from` at `from_z_mm`, when the straight
/// line from there to its entry lies in `cleared`, what the inlet's
/// blocks cleared at that level: a feed along it and a straight plunge
/// of one step at the plunge rate (capability 227, S37). Otherwise the
/// block keeps its descent from safe Z.
fn enter_from_above(
    block: &mut CutBlock,
    from: Point,
    from_z_mm: f64,
    cleared: &[Region],
    setup: &Setup<'_>,
) {
    if cleared.is_empty() || !line_within(cleared, from, block.entry, setup.tolerance_mm) {
        return;
    }
    let mut descent = Vec::with_capacity(2);
    if from.distance_to(block.entry) > EPS_MM {
        descent.push(Move::linear(
            Point3::new(block.entry.x, block.entry.y, from_z_mm),
            setup.rates.feed_mm_min,
        ));
    }
    descent.push(Move::linear(
        Point3::new(block.entry.x, block.entry.y, block.entry_z_mm),
        setup.rates.plunge_mm_min,
    ));
    block.descent_from = from;
    block.descent_from_z_mm = from_z_mm;
    block.descent = descent;
}

/// Where the last cut of `blocks` ends, in plan.
fn ended_at(blocks: &[CutBlock]) -> Option<Point> {
    let last = blocks.last()?;
    Some(last.cuts.last().map_or(last.exit, |m| m.to.xy()))
}

/// The toolpath of rest rough `op`; see [`super::generate`].
#[allow(
    clippy::too_many_lines,
    reason = "one rest rough from its levels to its checked moves"
)]
pub(super) fn rough(
    project: &Project,
    op: &SurfaceRoughOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    let chain = chain_of(project, op)?;
    let setup = Setup::of(project, op)?;
    let rest_of = op
        .rest_of
        .clone()
        .ok_or_else(|| CamError::internal("a rest rough with no rest_of"))?;
    let mut warnings = Vec::new();
    let parts = rest_parts(&setup, op, &chain, true, &mut warnings)?;
    let mut entry_warnings = EntryWarnings::default();
    let (mut had_room, mut found) = (false, false);
    let mut cut_parts: Vec<(ShapeRef, Vec<RestLevel>)> = Vec::new();
    // Slots: the part, a point of each thin rest-center region and its
    // depth.
    let mut slots: Vec<(usize, Point, f64)> = Vec::new();
    for part in &parts {
        let shape = shape_of(project, &part.part)?;
        let mut anchor: Option<Point> = None;
        let mut levels = Vec::new();
        for (area, band) in &part.levels {
            if area.clearable.is_empty() {
                continue;
            }
            let left = part.left.get(*band).map_or(&[][..], Vec::as_slice);
            let (regions, shapes) = nested(&area.clearable, &shape)?;
            let regions = nearest_first(regions, anchor);
            let settings = LevelSettings {
                op: &part.part.id,
                strategy: &part.part.clearance,
                wall: WallRings::First,
                direction: part.part.direction,
                entry: &part.part.entry,
                entry_tool: setup.entry_tool,
                step_over_fraction: setup.step_over_fraction,
                stepover_mm: setup.stepover_mm,
                radius_mm: setup.radius_mm,
                stock_to_leave_mm: part.part.leave_radial_mm,
                tolerance_mm: setup.tolerance_mm,
                references: &[],
                left: Some(left),
                relief_sites: false,
            };
            let plan = plan_level(&settings, &regions, &shapes, &mut anchor)?;
            had_room |= plan.rest_had_room;
            found |= plan.rest_found;
            let at = Level {
                pass: levels.len(),
                z_mm: area.level.z_mm,
                descent_from_z_mm: setup.safe_z_mm,
            };
            let blocks = cut_level(&plan, at, setup.rates, &mut entry_warnings);
            if blocks.is_empty() {
                continue;
            }
            let cut = CutLevel {
                allowed: plan.allowed,
                centres: plan.centre_regions,
                blocks,
            };
            check_level(&setup, op, &cut)?;
            let slot_mm = SLOT_FRACTION * setup.tool.diameter_mm;
            for region in &cut.centres {
                if has_slot(region, slot_mm, setup.tool.diameter_mm)
                    && let Some(v) = region.outer().polyline().vertices().first()
                {
                    slots.push((
                        cut_parts.len(),
                        v.point(),
                        part.surface.stock_top_z_mm() - area.level.z_mm,
                    ));
                }
            }
            levels.push(RestLevel {
                z_mm: area.level.z_mm,
                centres: cut.centres,
                blocks: cut.blocks,
            });
        }
        if !levels.is_empty() {
            for warning in part.surface.frees() {
                push_once(&mut warnings, warning);
            }
            cut_parts.push((shape, levels));
        }
    }
    for warning in entry_warnings.into_warnings(&op.id) {
        push_once(&mut warnings, warning);
    }
    if cut_parts.is_empty() {
        if had_room && !found {
            push_once(
                &mut warnings,
                Warning::RestOfClearsNothing {
                    op: op.id.clone(),
                    rest_of,
                    tool: setup.tool.name.clone(),
                    tool_id: setup.tool.id.clone(),
                },
            );
        } else if !had_room {
            push_once(
                &mut warnings,
                Warning::SurfaceNoRoom {
                    op: op.id.clone(),
                    tool: setup.tool.name.clone(),
                    tool_id: setup.tool.id.clone(),
                    diameter_mm: setup.tool.diameter_mm,
                    to_edge: op.boundary == dc_project::Boundary::ToModelEdge,
                },
            );
        }
        return Ok((Toolpath::default(), warnings));
    }

    // The inlets and the blocks in the order they are sequenced.
    let mut blocks = Vec::new();
    let mut checked: Vec<(f64, Vec<Region>)> = Vec::new();
    let mut slot_inlets: Vec<usize> = Vec::new();
    let mut inlet_count = 0_usize;
    for (index, (shape, levels)) in cut_parts.into_iter().enumerate() {
        let all: Vec<Region> = levels
            .iter()
            .flat_map(|l| l.centres.iter().cloned())
            .collect();
        let inlets = union(&all, &[], BOUNDARY_TOLERANCE_MM);
        for (_, p, _) in slots.iter().filter(|(part, _, _)| *part == index) {
            let inlet = inlet_count + inlet_of(&inlets, *p);
            if !slot_inlets.contains(&inlet) {
                slot_inlets.push(inlet);
            }
        }
        for level in &levels {
            checked.push((level.z_mm, level.centres.clone()));
        }
        if op.order == SurfaceOrder::ByLevel {
            for (pass, level) in levels.into_iter().enumerate() {
                for mut block in level.blocks {
                    block.shape = shape.clone();
                    block.pass = pass;
                    block.group = pass;
                    blocks.push(block);
                }
            }
            inlet_count += inlets.len().max(1);
            continue;
        }
        // By area: each inlet its own shape, its levels its passes.
        let mut per_inlet: Vec<Vec<(f64, Vec<CutBlock>)>> = vec![Vec::new(); inlets.len().max(1)];
        for level in levels {
            let mut at_level: Vec<Vec<CutBlock>> = vec![Vec::new(); per_inlet.len()];
            for block in level.blocks {
                let index = inlet_of(&inlets, block.entry).min(at_level.len() - 1);
                if let Some(list) = at_level.get_mut(index) {
                    list.push(block);
                }
            }
            for (index, list) in at_level.into_iter().enumerate() {
                if !list.is_empty()
                    && let Some(inlet) = per_inlet.get_mut(index)
                {
                    inlet.push((level.z_mm, list));
                }
            }
        }
        for inlet_levels in per_inlet {
            if inlet_levels.is_empty() {
                continue;
            }
            let inlet_shape = ShapeRef {
                profile: inlet_count,
                ..shape.clone()
            };
            inlet_count += 1;
            let mut above: Option<(f64, Vec<Region>, Point)> = None;
            for (pass, (z_mm, mut list)) in inlet_levels.into_iter().enumerate() {
                for block in &mut list {
                    block.shape = inlet_shape.clone();
                    block.pass = pass;
                    block.group = pass;
                }
                if let (Some((from_z_mm, cleared, from)), Some(first)) = (&above, list.first_mut())
                {
                    enter_from_above(first, *from, *from_z_mm, cleared, &setup);
                }
                let cleared: Vec<Region> = list.iter().filter_map(|b| b.cleared.clone()).collect();
                above = ended_at(&list).map(|end| (z_mm, cleared, end));
                blocks.extend(list);
            }
        }
    }
    if !slot_inlets.is_empty() {
        let deepest_mm = slots.iter().map(|(_, _, d)| *d).fold(0.0_f64, f64::max);
        push_once(
            &mut warnings,
            Warning::RestRoughSlots {
                op: op.id.clone(),
                places: slot_inlets.len(),
                deepest_mm,
            },
        );
    }

    let ctx = OpContext::new(
        project,
        &op.id,
        setup.tool,
        setup.rates,
        setup.thickness_mm,
        op.safe_z_mm,
    );
    let input = SequenceInput {
        stepover_mm: setup.stepover_mm,
        // As a rough's: a link stays down a step-over and a half at most.
        tool_diameter_mm: (LINK_STEPOVERS - 1.0) * setup.stepover_mm,
        ..SequenceInput::new(&ctx, blocks)
    };
    let mut toolpath = sequence(&input)?;
    limit_descents(&mut toolpath, setup.rates);
    ctx.check_on_stock(&toolpath, setup.radius_mm)?;
    if let Some(problem) = check_moves(
        &toolpath,
        setup.thickness_mm,
        &checked,
        2.0 * setup.tolerance_mm + 1e-3,
    ) {
        return Err(CamError::internal(problem));
    }
    Ok((toolpath, warnings))
}

/// S37 on `toolpath`, a rest rough's, in project space: `None` when it
/// holds, else what breaks it. Below `top_mm`, the stock top, no rapid
/// moves in plan; a feed that does not go down lies in the centers of
/// its level, the highest of `levels` at or below it; and one that goes
/// down in the centers of some level at or below its lowest point. An
/// arc is read at its ends; a straight move every [`LINK_STEP_MM`].
#[must_use]
pub(crate) fn check_moves(
    toolpath: &Toolpath,
    top_mm: f64,
    levels: &[(f64, Vec<Region>)],
    tolerance_mm: f64,
) -> Option<&'static str> {
    let mut from: Option<Point3> = None;
    for mv in &toolpath.moves {
        let Some(start) = from.replace(mv.to) else {
            continue;
        };
        let lowest_mm = start.z.min(mv.to.z);
        if lowest_mm >= top_mm - EPS_MM || mv.is_dwell() {
            continue;
        }
        if mv.is_rapid() {
            if start.xy().distance_to(mv.to.xy()) > EPS_MM {
                return Some("a rest rough's rapid moves across below the stock top");
            }
            continue;
        }
        let at_or_below = levels
            .iter()
            .filter(|(z_mm, _)| *z_mm <= lowest_mm + EPS_MM);
        let inside = |regions: &[Region]| match mv.kind {
            MoveKind::Linear => line_inside(regions, start.xy(), mv.to.xy(), tolerance_mm),
            _ => {
                near_regions(regions, start.xy(), tolerance_mm)
                    && near_regions(regions, mv.to.xy(), tolerance_mm)
            }
        };
        let held = if mv.to.z < start.z - EPS_MM {
            at_or_below.into_iter().any(|(_, regions)| inside(regions))
        } else {
            at_or_below
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .is_some_and(|(_, regions)| inside(regions))
        };
        if !held {
            return Some("a rest rough's feed below the stock top leaves its own areas");
        }
    }
    None
}

#[cfg(test)]
mod tests;
