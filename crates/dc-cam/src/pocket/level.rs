// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/pocket.ts
//   src/engine/toolpaths/pocketPatterns.ts

//! One level of clearing (`docs/specs/phase-7/design.md`, "Algorithms →
//! Surface Rough", step 3): [`plan_level`] lays out the rings or raster
//! lines of a set of regions with their entries, and [`cut_level`] cuts
//! that plan at one Z. A Pocket plans its regions once and cuts the plan
//! at every pass height; an operation whose regions change with depth
//! plans and cuts each level apart. Nothing here reads another level: a
//! plan is of its own regions only, and where a descent starts is the
//! caller's to say.
//!
//! The tool-centre region is a region inset by the tool radius and the
//! stock to leave, which is the edge of a flat cutter's cut at the level
//! and the widest any cutter of that radius reaches. Whether that suits
//! the cutter is the caller's check, as are the operation's warnings,
//! the order and links of the blocks ([`crate::sequence`](fn@crate::sequence))
//! and S9.

use super::raster::{self, RasterSettings};
use super::rest;
use super::rings::{Ring, RingTree, WallRings, inset_region};
use super::{MAX_RINGS, entry_regions, ring_path};
use crate::block::CutBlock;
use crate::entry::{self, EntryDomain, EntryPlan, EntryTool, EntryWarnings};
use crate::error::{CamError, ShapeRef, at};
use crate::profile::region_outer;
use crate::relief::{self, Site};
use crate::tabs::{LapRates, lap_cuts};
use dc_geometry::{Contour, Point, Polyline, Region};
use dc_project::{ClearanceStrategy, CutDirection, Entry, OperationId};

/// What a level is cleared with: the same for every level of an
/// operation.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LevelSettings<'a> {
    /// The operation, for errors.
    pub op: &'a OperationId,
    /// Offset rings or raster lines.
    pub strategy: &'a ClearanceStrategy,
    /// Where the wall rings go, if they are cut.
    pub wall: WallRings,
    /// Climb or conventional, for the rings.
    pub direction: CutDirection,
    /// How each ring or line is reached.
    pub entry: &'a Entry,
    /// The tool as its entries need it; its diameter is the cutter's.
    pub entry_tool: EntryTool,
    /// The step-over as a fraction of the diameter, for
    /// [`CamError::InvalidStepOver`].
    pub step_over_fraction: f64,
    /// The step-over, mm.
    pub stepover_mm: f64,
    /// The tool's radius, mm.
    pub radius_mm: f64,
    /// Material left on every wall and island, mm, 0 or more.
    pub stock_to_leave_mm: f64,
    /// The project's flatten tolerance, mm.
    pub tolerance_mm: f64,
    /// What rest machining rests on; empty to clear the regions whole.
    pub references: &'a [rest::Reference],
    /// A leftover the caller worked out, for every region alike (a rest
    /// rough's at its level, `surface::rough::rest`): rest machining
    /// keeps the tool centers within the radius of it, as with
    /// `references`, which are then not read. `None` for every other
    /// operation.
    pub left: Option<&'a [Region]>,
    /// Whether [`LevelPlan::sites`] is wanted (corner relief).
    pub relief_sites: bool,
}

/// One ring or raster path of a plan, in cut order.
#[derive(Debug, Clone)]
struct LevelPath {
    /// The shape its region is named after.
    shape: ShapeRef,
    /// A ring oriented and starting at its entry, or a line from start to
    /// end.
    path: Polyline,
    /// The tool-centre area it has cleared.
    cleared: Option<Region>,
    /// Its placed entry; `None` plunges.
    entry: Option<EntryPlan>,
}

/// The clearing of a set of regions at one level, whatever its Z: every
/// ring and raster path in cut order with its entry, and the areas the
/// caller's checks need.
#[derive(Debug, Clone, Default)]
pub(crate) struct LevelPlan {
    paths: Vec<LevelPath>,
    /// Every tool-centre region cut, for the S9 check on descents.
    pub centre_regions: Vec<Region>,
    /// The material the level may cut, for S9: each region less the
    /// stock to leave, whether or not the tool fits it.
    pub allowed: Vec<Region>,
    /// Each cut region's cleared loops and tool-centre rings, for corner
    /// relief; empty unless [`LevelSettings::relief_sites`].
    pub sites: Vec<Site>,
    /// The regions the tool does not fit, by their index in the regions
    /// planned, ascending. Nothing of them is cut.
    pub no_room: Vec<usize>,
    /// Rest machining: whether the tool fits some region.
    pub rest_had_room: bool,
    /// Rest machining: whether some region had anything left to clear.
    pub rest_found: bool,
}

/// Where and from where a plan is cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Level {
    /// The pass index of the blocks, and their group
    /// ([`CutBlock::pass`], [`CutBlock::group`]).
    pub pass: usize,
    /// The Z cut at, mm, project space.
    pub z_mm: f64,
    /// The Z, mm, a ramp or helix starts from
    /// ([`CutBlock::descent_from_z_mm`]): safe Z, or lower where the
    /// caller knows everything above the plan's regions is cleared
    /// ([`entry::descent_start_z_mm`]).
    pub descent_from_z_mm: f64,
}

/// Plans the clearing of `regions`, nested from the contours of `shapes`
/// (`Region::outer_index`), with `settings`: Pocket design steps 2 to 9
/// (`docs/specs/phase-2/design.md`, "Algorithms → Pocket"). Each region
/// is inset by the tool radius plus the stock to leave, kept where rest
/// machining has something left, and laid out as rings or raster lines,
/// every one with an entry placed in what its own region clears.
///
/// `anchor` is where the tool was before the level, if anywhere: the
/// first path starts nearest it, and it is moved to the end of the last.
///
/// # Errors
///
/// [`CamError::InvalidStepOver`] when a region would need more than
/// [`MAX_RINGS`] rings or lines, and [`CamError::Internal`] for a region
/// whose outline is of no shape.
pub(crate) fn plan_level(
    settings: &LevelSettings<'_>,
    regions: &[Region],
    shapes: &[(ShapeRef, Contour)],
    anchor: &mut Option<Point>,
) -> Result<LevelPlan, CamError> {
    let LevelSettings {
        op,
        strategy,
        wall,
        direction,
        entry,
        entry_tool,
        step_over_fraction,
        stepover_mm,
        radius_mm,
        stock_to_leave_mm,
        tolerance_mm,
        references,
        left: given_left,
        relief_sites,
    } = *settings;
    let invalid_step_over = || CamError::InvalidStepOver {
        op: op.clone(),
        step_over_fraction,
    };
    let mut plan = LevelPlan::default();
    let mut root_index = 0;
    for (index, region) in regions.iter().enumerate() {
        let shape = region_outer(region, shapes)?;
        // The material this region's cuts may reach.
        let region_allowed = if stock_to_leave_mm > 0.0 {
            inset_region(region, stock_to_leave_mm, tolerance_mm)
        } else {
            vec![region.clone()]
        };
        plan.allowed.extend(region_allowed.iter().cloned());
        // Design step 2: the tool centre stays `r + stock to leave` off every
        // wall and island.
        let tool_centre = inset_region(region, radius_mm + stock_to_leave_mm, tolerance_mm);
        if tool_centre.is_empty() {
            plan.no_room.push(index);
            continue;
        }
        // Design step 3: a rest operation keeps only the tool centres that
        // touch what its references left.
        let (tool_centre, left) = if let Some(given) = given_left {
            plan.rest_had_room = true;
            let (centre, near) = rest_centres(region, &tool_centre, given, radius_mm, tolerance_mm);
            if centre.is_empty() {
                continue;
            }
            plan.rest_found = true;
            (centre, Some(near))
        } else if references.is_empty() {
            (tool_centre, None)
        } else {
            plan.rest_had_room = true;
            let left = rest::left_by(region, stock_to_leave_mm, references, tolerance_mm);
            let centre = rest::rest_centre(&tool_centre, &left, radius_mm, tolerance_mm);
            if centre.is_empty() {
                continue;
            }
            plan.rest_found = true;
            (centre, Some(left))
        };
        // A rest operation skips the root rings that run along the
        // leftover's edge against the cleared area, cutting only air. The
        // tool-centre region itself is unchanged, as are the entry domain
        // and every ring's cleared area.
        let keep = |ring: &Ring| match &left {
            Some(left) => {
                ring.node != 0 || !rest::in_air(&ring.contour, left, radius_mm, tolerance_mm)
            }
            None => true,
        };
        plan.centre_regions.extend(tool_centre.iter().cloned());
        if relief_sites {
            plan.sites
                .push(relief::pocket_site(&region_allowed, &tool_centre, shape));
        }
        for root in tool_centre {
            if let ClearanceStrategy::Raster { angle_deg } = *strategy {
                let raster = RasterSettings {
                    stepover_mm,
                    radius_mm,
                    angle_deg,
                    tolerance_mm,
                    wall,
                    direction,
                };
                let paths = raster::region_paths(&root, root_index, &raster, &keep, anchor)?
                    .ok_or_else(invalid_step_over)?;
                // Raster lines reach the tool-centre region's edge at every
                // wall pass, so the whole root is cleared each pass.
                let domain = (*entry != Entry::Plunge).then(|| {
                    EntryDomain::new(
                        std::slice::from_ref(&root),
                        entry_tool.diameter_mm,
                        tolerance_mm,
                    )
                });
                plan.paths.extend(paths.into_iter().map(|(path, cleared)| {
                    let entry = domain
                        .as_ref()
                        .zip(path.vertices().first())
                        .map(|(d, v)| entry::plan(d, entry, v.point(), &entry_tool));
                    LevelPath {
                        shape: shape.clone(),
                        path,
                        cleared,
                        entry,
                    }
                }));
                root_index += 1;
                continue;
            }
            let tree = RingTree::build(root, stepover_mm, radius_mm, tolerance_mm, MAX_RINGS)
                .ok_or_else(invalid_step_over)?;
            let domain = if *entry == Entry::Plunge {
                None
            } else {
                let regions = entry_regions(&tree, wall)?;
                Some(EntryDomain::new(
                    &regions,
                    entry_tool.diameter_mm,
                    tolerance_mm,
                ))
            };
            for ring in tree.walk_keeping(wall, anchor, &keep)? {
                let node = at(&tree.nodes, ring.node, "a ring is of no node of its tree")?;
                let entry = domain
                    .as_ref()
                    .map(|d| entry::plan(d, entry, ring.start, &entry_tool));
                plan.paths.push(LevelPath {
                    shape: shape.clone(),
                    cleared: Some(node.region.clone()),
                    path: ring_path(ring, direction),
                    entry,
                });
            }
        }
    }
    Ok(plan)
}

/// The tool centers of `region`, whose own tool-center region is
/// `tool_centre`, that touch `left`, a leftover worked out for many
/// regions at once: the points within `radius_mm` of the pieces of
/// `left` whose box comes within `radius_mm` of the region's
/// ([`rest::rest_centre`]), and those pieces. Both empty when no piece
/// is near.
pub(crate) fn rest_centres(
    region: &Region,
    tool_centre: &[Region],
    left: &[Region],
    radius_mm: f64,
    tolerance_mm: f64,
) -> (Vec<Region>, Vec<Region>) {
    let Some(bounds) = region.outer().polyline().bounds() else {
        return (Vec::new(), Vec::new());
    };
    let near: Vec<Region> = left
        .iter()
        .filter(|piece| {
            piece.outer().polyline().bounds().is_some_and(|b| {
                b.min.x <= bounds.max.x + radius_mm
                    && b.max.x >= bounds.min.x - radius_mm
                    && b.min.y <= bounds.max.y + radius_mm
                    && b.max.y >= bounds.min.y - radius_mm
            })
        })
        .cloned()
        .collect();
    if near.is_empty() {
        return (Vec::new(), near);
    }
    let centre = rest::rest_centre(tool_centre, &near, radius_mm, tolerance_mm);
    (centre, near)
}

/// The blocks of `plan` cut at `level`, in cut order: each ring or raster
/// path at `level.z_mm` at `rates`, reached by its entry from
/// `level.descent_from_z_mm` (a plunge, which the sequencer writes, has
/// no moves). An entry that fell back or shrank its helix is recorded in
/// `entry_warnings`.
pub(crate) fn cut_level(
    plan: &LevelPlan,
    level: Level,
    rates: LapRates,
    entry_warnings: &mut EntryWarnings,
) -> Vec<CutBlock> {
    let Level {
        pass,
        z_mm,
        descent_from_z_mm,
    } = level;
    let mut blocks = Vec::with_capacity(plan.paths.len());
    for LevelPath {
        shape,
        path,
        cleared,
        entry,
    } in &plan.paths
    {
        let Some(start) = path.vertices().first().map(|v| v.point()) else {
            continue;
        };
        // A ring ends where it starts; a raster line at its far end.
        let exit = if path.is_closed() {
            start
        } else {
            path.vertices().last().map_or(start, |v| v.point())
        };
        let Some(lap) = lap_cuts(path, z_mm, None, rates) else {
            continue;
        };
        let (descent_from, descent) = match entry {
            Some(entry) => {
                let descent = entry.descend(descent_from_z_mm, z_mm);
                entry_warnings.record(shape, &descent);
                (descent.from, descent.moves)
            }
            None => (start, Vec::new()),
        };
        blocks.push(CutBlock {
            shape: shape.clone(),
            pass,
            z_mm,
            descent_from,
            descent_from_z_mm,
            descent,
            entry: start,
            entry_z_mm: z_mm,
            cuts: lap.moves,
            exit,
            // Clearing never cuts a part free.
            frees: false,
            cleared: cleared.clone(),
            group: pass,
        });
    }
    blocks
}
