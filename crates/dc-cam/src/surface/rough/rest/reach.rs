// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What a Surface Rough leaves unreached, and how much of it a smaller
//! bit's rest rough would reach (`docs/specs/phase-7/rest-rough.md`,
//! capabilities 244 to 247). Advice, read by the window on demand: no
//! generator calls it.
//!
//! What a rough leaves at one of its levels is capability 226's
//! `Left_k`, made as a rest rough of it makes it ([`super::left_of`]):
//! the level's area less its opening by the rough's radius and radial
//! leave. Its chain's first rough gives the levels. What it leaves in
//! all is every level's, seen from above: their union in plan.
//!
//! What a rest rough of it would reach at a level is what its generator
//! would cut there: its tool centers at the level ([`super::centres_at`],
//! its own area inset by its radius and radial leave, kept within its
//! radius of `Left_k`), grown by its radius and radial leave, the skin
//! it leaves counted as reached as the rough's is. The share is what of
//! the rough's leftover is not left after that, by area.
//!
//! Y-up: everything here is areas.

use super::super::{Setup, Z_TOLERANCE_MM, level_areas_at, levels_for, parts_of, shape_of};
use super::{centres_at, chain_of, left_and_reached, with_targets};
use crate::error::CamError;
use crate::surface::Surface;
use crate::surface::boundary::{self, BOUNDARY_TOLERANCE_MM};
use dc_geometry::{Region, area_mm2, difference, union};
use dc_project::{Project, SurfaceOrder, SurfaceRoughOp, Tool};

/// The smallest piece of what is left that counts, mm²: a sliver under
/// this is the booleans' rounding, not material a bit is sent for
/// (capability 244). It is the corner a 1.4 mm bit leaves where two
/// walls meet square.
pub const PLACE_MIN_MM2: f64 = 0.1;

/// What a Surface Rough leaves unreached, seen from above (capability
/// 244).
#[derive(Debug, Clone, PartialEq)]
pub struct Unreached {
    /// The pieces, each at least [`PLACE_MIN_MM2`]: the union over every
    /// level of what the rough left there.
    pub regions: Vec<Region>,
    /// Their area, mm².
    pub area_mm2: f64,
    /// How many pieces: the places.
    pub places: usize,
    /// Whether the rough cuts nothing at all (capability 280): it has no
    /// level, or at none of them does its bit, with its radial leave,
    /// fit in its area. Its read-out then says so.
    pub cuts_nothing: bool,
    /// What it left at each level, by part (each target on its own with
    /// several), its chain's first rough's levels highest first: what a
    /// rest rough of it rests on.
    levels: Vec<Vec<LeftAt>>,
}

/// What a rough left at one level.
#[derive(Debug, Clone, PartialEq)]
struct LeftAt {
    z_mm: f64,
    left: Vec<Region>,
}

impl Unreached {
    /// `levels`, what was left at each level, joined in plan without the
    /// pieces under [`PLACE_MIN_MM2`].
    fn of(levels: Vec<Vec<LeftAt>>, cuts_nothing: bool) -> Self {
        let regions = pieces(
            levels
                .iter()
                .flatten()
                .flat_map(|at| at.left.iter().cloned())
                .collect(),
        );
        Self {
            area_mm2: area_mm2(&regions),
            places: regions.len(),
            cuts_nothing,
            regions,
            levels,
        }
    }
}

/// `regions` joined, without the pieces under [`PLACE_MIN_MM2`].
fn pieces(regions: Vec<Region>) -> Vec<Region> {
    if regions.is_empty() {
        return regions;
    }
    union(&regions, &[], BOUNDARY_TOLERANCE_MM)
        .into_iter()
        .filter(|r| r.area_mm2() >= PLACE_MIN_MM2)
        .collect()
}

/// What Surface Rough `op` of `project` leaves unreached (capability
/// 244): at each of its chain's first rough's levels, its area there
/// less its opening by its tool's radius and radial leave, the levels'
/// union in plan. `None` when `stop` said to stop, which it is asked
/// between the steps of the work.
///
/// # Errors
///
/// As [`crate::generate_surface_rough`], for whatever stops the levels
/// being made.
pub fn surface_unreached(
    project: &Project,
    op: &SurfaceRoughOp,
    stop: &mut dyn FnMut() -> bool,
) -> Result<Option<Unreached>, CamError> {
    let mut found = || -> Result<Option<Unreached>, CamError> {
        let setup = Setup::of(project, op)?;
        let mut levels = Vec::new();
        let mut cuts = false;
        for part in parts(op) {
            let Some(areas) = part_areas(project, op, &part, &setup, stop)? else {
                return Ok(None);
            };
            let reach_mm = setup.radius_mm + op.leave_radial_mm;
            let mut left = Vec::with_capacity(areas.len());
            for (z_mm, clearable) in areas {
                if stop() {
                    return Ok(None);
                }
                let (left_there, reached) = left_and_reached(&clearable, reach_mm);
                cuts |= reached;
                left.push(LeftAt {
                    z_mm,
                    left: left_there,
                });
            }
            levels.push(left);
        }
        if stop() {
            return Ok(None);
        }
        Ok(Some(Unreached::of(levels, !cuts)))
    };
    found().map_err(|e| e.for_op(&op.id))
}

/// The share of `of`, what a rough leaves ([`surface_unreached`]), that
/// rest rough `rest` cut with `tool` would reach (capability 245): what
/// of `of` is not left once, at each level, its tool centers there, as
/// its generator plans them, are grown by its radius and radial leave;
/// by area, from 0 to 1. `rest` rests on that rough and need not be in
/// the project, nor `tool`; `rest.tool` is not read. `None` when `stop`
/// said to stop.
///
/// # Errors
///
/// As [`surface_unreached`].
pub fn rest_reach_share(
    project: &Project,
    rest: &SurfaceRoughOp,
    tool: &Tool,
    of: &Unreached,
    stop: &mut dyn FnMut() -> bool,
) -> Result<Option<f64>, CamError> {
    if of.regions.is_empty() || of.area_mm2 <= 0.0 {
        return Ok(Some(0.0));
    }
    let mut found = || -> Result<Option<f64>, CamError> {
        let setup = Setup::with_tool(project, rest, tool)?;
        let clear_mm = setup.radius_mm + rest.leave_radial_mm;
        let mut still: Vec<Region> = Vec::new();
        for (part, left) in parts(rest).iter().zip(&of.levels) {
            let Some(areas) = part_areas(project, rest, part, &setup, stop)? else {
                return Ok(None);
            };
            let shape = shape_of(project, part)?;
            for at in left {
                if stop() {
                    return Ok(None);
                }
                if at.left.is_empty() {
                    continue;
                }
                let own = areas
                    .iter()
                    .find(|(z_mm, _)| (z_mm - at.z_mm).abs() <= Z_TOLERANCE_MM)
                    .map_or(&[][..], |(_, clearable)| clearable.as_slice());
                let centres = centres_at(&setup, part, &shape, own, &at.left)?;
                if centres.is_empty() {
                    still.extend(at.left.iter().cloned());
                    continue;
                }
                let reached = boundary::grown(&centres, clear_mm);
                still.extend(difference(&at.left, &reached, BOUNDARY_TOLERANCE_MM));
            }
        }
        if stop() {
            return Ok(None);
        }
        let still = pieces(still);
        let reached = if still.is_empty() {
            of.regions.clone()
        } else {
            difference(&of.regions, &still, BOUNDARY_TOLERANCE_MM)
        };
        Ok(Some((area_mm2(&reached) / of.area_mm2).clamp(0.0, 1.0)))
    };
    found().map_err(|e| e.for_op(&rest.id))
}

/// A level's height, mm, and what the cutter's body may be over there.
type AreaAt = (f64, Vec<Region>);

/// The parts `op` is taken in: each target on its own with several, as
/// a rest rough of it (by area) cuts them.
fn parts(op: &SurfaceRoughOp) -> Vec<SurfaceRoughOp> {
    parts_of(&SurfaceRoughOp {
        order: SurfaceOrder::ByArea,
        ..op.clone()
    })
}

/// The areas of `part`, a part of `op` cut as `setup` says, at each of
/// `op`'s chain's first rough's levels at or above its floor, highest
/// first: each level's height and what the cutter's body may be over
/// there. Empty when its floor leaves nothing; `None` when `stop` said
/// to stop.
fn part_areas(
    project: &Project,
    op: &SurfaceRoughOp,
    part: &SurfaceRoughOp,
    setup: &Setup<'_>,
    stop: &mut dyn FnMut() -> bool,
) -> Result<Option<Vec<AreaAt>>, CamError> {
    if stop() {
        return Ok(None);
    }
    let chain = chain_of(project, op)?;
    let all = parts(op);
    // As `whole_of`, with the tool it is cut with.
    let whole = if all.len() > 1 {
        let cut_as = SurfaceRoughOp {
            order: SurfaceOrder::ByArea,
            ..op.clone()
        };
        Some(Surface::of_rough_with(project, &cut_as, setup.tool)?)
    } else {
        None
    };
    let surface = Surface::of_rough_with(project, part, setup.tool)?;
    if !surface.warnings().is_empty() {
        return Ok(Some(Vec::new()));
    }
    let levels = match chain.first() {
        Some(root) => {
            let root_setup = Setup::of(project, root)?;
            let root_part = with_targets(root, part);
            let root_surface = Surface::of_rough(project, &root_part)?;
            if !root_surface.warnings().is_empty() {
                return Ok(Some(Vec::new()));
            }
            levels_for(&root_setup, &root_surface, &root_part)?
        }
        None => levels_for(setup, &surface, part)?,
    };
    let floor_mm = surface.floor_z_mm();
    let levels: Vec<_> = levels
        .into_iter()
        .filter(|level| level.z_mm >= floor_mm - Z_TOLERANCE_MM)
        .collect();
    if stop() {
        return Ok(None);
    }
    let areas = level_areas_at(setup, &surface, whole.as_ref(), part, levels)?;
    Ok(Some(
        areas
            .into_iter()
            .map(|area| (area.level.z_mm, area.clearable))
            .collect(),
    ))
}
