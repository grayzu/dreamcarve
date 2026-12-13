// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceCleanup.ts
//   (generateFinishSurfaceCleanupToolpath: a wall pass for each column
//   of walls at its deepest level, the floors no deeper level covers,
//   the floor's first ring less what the walls cut, the order of a
//   level)

//! The cleanup after roughing (`docs/specs/phase-7/design.md`,
//! "Algorithms → Cleanup"; functional spec, capability 146): when a
//! Surface Finish sets `cleanup`, its toolpath begins with one pass along
//! the walls and over the floors of the terraces a Surface Rough left at
//! their final level, and then the strategy's passes follow.
//!
//! **The terraces are the rough's.** The levels and their areas are
//! those of the nearest enabled Surface Rough before the finish that
//! shares a target with it, made by `rough` exactly as that rough makes
//! them ([`rough::terraces`]): its step-down, its flats, its leaves, its
//! sections and what it protects under an overhang. With no such rough
//! they are the levels a rough with the finish's own tool, step-down
//! and leave would have. When that rough is a rest rough, they are its
//! chain's first rough's, and what each rest of the chain reached at a
//! level counts as cleared there too (rest-rough spec, capability 232).
//!
//! **Where a pass may be, at a level.** What the rough protects at the
//! level (the models' section lowered by its axial leave, everything
//! protected above, the tabs) is `P`. The cutter's centre stays
//! `R + leave + stand-off` from `P`: the finish's own radius and stock
//! to leave, not the rough's, so the skin the rough left on a wall is
//! taken off; and the stand-off a Waterline's rings have
//! ([`super::waterline::stand_off_mm`]), what the fine cells may
//! overstate a wall by, so the pass is not held up by the wall's top. It
//! stays inside the finish's domain and on the stock, and, after a rough,
//! within what the rough cleared at the level: its cutter's centre area
//! grown by the difference of the two clearances. So it never reaches
//! uncut stock the rough did not open.
//!
//! **Walls.** A level's wall paths are the outlines of `P` grown by that
//! clearance, cut to where the pass may be. Going down the levels, a
//! path that overlaps a path of the level above (as upstream: the share
//! of the two's area or of their boxes they have in common, half or
//! more) is the same wall, found lower: each wall is cut once, at the
//! deepest level it is found, the terrace's final level.
//!
//! **Floors.** At each level that is a flat of the models, or the
//! operation's floor, the area where the pass may be less what a deeper
//! such level covers is that terrace's floor, kept where it touches the
//! targets' outline (or, at a recess's floor, the recess). It is cleared
//! in rings a spacing apart from its edge inwards; its edge is not cut
//! again where a wall pass at the level runs along it.
//!
//! **Heights.** Every pass of a level is at the rough's level lowered by
//! the rough's axial leave and raised by the finish's leave, and never
//! below the floor: the surface the rough's section was taken at, with
//! the finish's leave on it. Each pass is then followed as a Waterline's
//! ring is ([`Probe::lifted_over_mm`] every [`FOLLOW_STEP_MM`] where the
//! surface asks more than the level), so every point is at or above what
//! the safety pass holds a finish to, `Refined::drop + leave`, on the
//! same fine cells, by construction; on a flat and beside a wall nothing
//! asks more, and the pass is level.
//!
//! **Order and links.** Levels top down; at a level the walls, closed
//! first, each nearest the tool, then the floor's rings, nearest first.
//! A link stays down within a level only inside the level's floor area
//! and within two spacings, where the surface lets it
//! ([`Cut::enter`]); between levels the tool always goes to safe Z.
//! Every move that goes down is fed so it falls no faster than the
//! plunge rate (S26).
//!
//! **Tools.** The walls take an end mill or a ball nose; the floors an
//! end mill ([`CamError::SurfaceCleanupCutter`]).
//!
//! Changed from upstream:
//! - It is an option of Surface Finish, cut with the finish's tool, not
//!   an operation of its own; its levels are the rough's, not 32 of the
//!   model's height.
//! - Floors are cleared in rings only: no seeded circles, no raster,
//!   no slot feed or engagement, no tangent links.
//! - A wall is a wall of what the rough protects, found from `P` grown,
//!   not a ring of the level's area probed for facing a target; the
//!   walls of a recess and of the boundary are not cleaned.
//! - Upstream's warnings for both passes off, for a stock to leave and
//!   for no contour are not raised: both off asks nothing, the leave is
//!   honoured, and a cleanup that finds no terrace cuts nothing.
//! - Rings are round-cornered and stand off the walls (above).
//!
//! Y-up: the direction of a ring is the 2.5D Profile's rule, as a
//! Waterline's is: for a clockwise spindle, Climb is clockwise round
//! material the tool is outside of and counter-clockwise inside a
//! hollow. Everything else here is areas, distances and heights.

use super::boundary::{self, BOUNDARY_TOLERANCE_MM};
use super::parallel::{Cut, FOLLOW_STEP_MM, MAX_CELL_READS, MAX_PASSES, MAX_POINTS, Probe, Setup};
use super::rough::{self, Terrace};
use super::waterline::{Leaf, clipped, entered_nearest, leaf_points, spaced, stand_off_mm};
use super::{FINE_CELL_MM, Surface, limited_cell_mm};
use crate::context::{OpContext, step_down_mm, tool_of};
use crate::error::CamError;
use crate::toolpath::Toolpath;
use crate::warning::Warning;
use dc_geometry::{
    Contour, Point, Point3, Polyline, Region, Vertex, difference, intersection, nest,
};
use dc_project::{
    Cleanup, ClearanceStrategy, CutDirection, Entry, FinishDirection, Operation, Project,
    SurfaceFinishOp, SurfaceOrder, SurfaceRoughOp, Tool, ToolKind,
};

/// A stretch of a pass longer than this is read in halves first, mm,
/// so a long flat is read once and not a step at a time.
const WHOLE_STRETCH_MM: f64 = 8.0 * FOLLOW_STEP_MM;

/// The arcs of a pass are cut as chords this near them, mm: within the
/// stand-off's allowance for flattening.
const FLATTEN_MM: f64 = 0.005;

/// How far past the stand-off a finish with a cleanup reaches round its
/// models, mm: a Waterline's margin, so the two make one domain.
const DOMAIN_MARGIN_MM: f64 = 0.005;

/// How far inside the rough's boundary what it protects is read, beyond
/// what thinning cost, mm: the band the rough's own area was cleaned
/// by at the boundary's edge is not a wall.
const PROTECTED_MARGIN_MM: f64 = 0.005;

/// How far past what the rough cleared, beyond the difference of the
/// two clearances, a pass may reach, mm: so a wall pass is not on the
/// edge of where it may be.
const REACH_SLACK_MM: f64 = 0.01;

/// Two wall paths of successive levels that share this much are one
/// wall (upstream's `WALL_COLUMN_OVERLAP_THRESHOLD`).
const COLUMN_OVERLAP: f64 = 0.5;

/// Two closed wall paths of one level that share this much are one
/// (upstream's duplicate prune).
const SAME_WALL_OVERLAP: f64 = 0.98;

/// A piece of a floor's edge this near a wall pass of its level is that
/// wall, cut already, mm.
const ON_WALL_MM: f64 = 0.01;

/// How far outside a level's floor area a link that stays down may
/// pass, mm.
const LINK_SLACK_MM: f64 = 0.005;

/// The cleanup `op` asks for: `None` when it asks for no pass.
pub(super) fn asked(op: &SurfaceFinishOp) -> Option<Cleanup> {
    op.cleanup.filter(|c| c.walls || c.floors)
}

/// `op` without its cleanup: what its strategy cuts after it.
pub(super) fn without(op: &SurfaceFinishOp) -> SurfaceFinishOp {
    SurfaceFinishOp {
        cleanup: None,
        ..op.clone()
    }
}

/// How far past its cutter's radius round the models a finish with a
/// cleanup reaches *Around the model*, mm: the wall pass at a model's
/// foot stands its leave and its stand-off off the wall. The same as a
/// Waterline's ([`super::waterline::beyond_mm`]), so a Waterline with a
/// cleanup has one domain whichever asks; nothing without a cleanup.
pub(super) fn beyond_mm(op: &SurfaceFinishOp) -> f64 {
    if asked(op).is_none() {
        return 0.0;
    }
    let leave_mm = if op.leave_mm.is_finite() {
        op.leave_mm.max(0.0)
    } else {
        0.0
    };
    leave_mm + stand_off_mm(FINE_CELL_MM) + DOMAIN_MARGIN_MM
}

/// The cleanup of Surface Finish `op` of `project`, on the surface of
/// `cell_mm` its strategy is cut on ([`super::surface_finish_cell_mm`]):
/// what its toolpath begins with. Empty when it asks for no pass, when
/// its surface has nothing to cut, and when no terrace has a wall or a
/// floor to clean.
///
/// # Errors
///
/// As the finish's own checks; [`CamError::SurfaceCleanupCutter`] for a
/// tool that cannot cut the passes asked; as
/// [`super::generate_surface_rough`] for the rough the terraces are
/// read from (with no rough, the finish's step-down unset is
/// [`CamError::MissingStepDown`]); [`CamError::SurfaceTooFine`] for
/// more rings, heights or moves than one operation may cut.
pub(super) fn generate(
    project: &Project,
    op: &SurfaceFinishOp,
    cell_mm: f64,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    clean(project, op, cell_mm).map_err(|e| e.for_op(&op.id))
}

/// The heights of the terraces `op` cleans, every part's, highest first
/// within each: the rough's levels, or the finish's own.
#[cfg(test)]
pub(super) fn terrace_levels(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<Vec<f64>, CamError> {
    let (rough_op, _) = source_rough(project, op)?;
    let (parts, _) = rough::terraces(project, &rough_op)?;
    Ok(parts.iter().flatten().map(|t| t.z_mm).collect())
}

/// Refuses a tool that cannot cut the passes `asked`.
fn check_cutter(op: &SurfaceFinishOp, tool: &Tool, asked: Cleanup) -> Result<(), CamError> {
    let passes = match tool.cutter {
        ToolKind::EndMill => None,
        ToolKind::BallNose if !asked.floors => None,
        ToolKind::BallNose => Some("floors"),
        _ if asked.walls && asked.floors => Some("walls and floors"),
        _ if asked.walls => Some("walls"),
        _ => Some("floors"),
    };
    match passes {
        None => Ok(()),
        Some(passes) => Err(CamError::SurfaceCleanupCutter {
            op: op.id.clone(),
            tool: tool.name.clone(),
            tool_id: tool.id.clone(),
            cutter: tool.cutter.describe(),
            passes,
        }),
    }
}

/// The Surface Rough `op`'s terraces are read from, and whether it is
/// one of the project's: the nearest enabled one before `op` that shares
/// a target with it (every one, for an `op` not in the project, as if it
/// were added last); else a rough with `op`'s own tool, step-down,
/// boundary and leave, which is what the finish's own step-down means.
fn source_rough(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(SurfaceRoughOp, bool), CamError> {
    let end = project
        .operations
        .iter()
        .position(|o| o.id() == &op.id)
        .unwrap_or(project.operations.len());
    let before = project.operations.get(..end).unwrap_or_default();
    for other in before.iter().rev() {
        if let Operation::SurfaceRough(rough) = other
            && rough.enabled
            && rough.targets.iter().any(|t| op.targets.contains(t))
        {
            return Ok((rough.clone(), true));
        }
    }
    let tool = tool_of(project, &op.id, &op.tool)?;
    let step_down_mm = step_down_mm(&op.id, op.step_down_mm, tool)?;
    // The rough's stepover only sizes the cells a heightmap's sections
    // are read on.
    let step_over_fraction = op
        .step_over_fraction
        .or(tool.step_over_fraction)
        .filter(|f| f.is_finite() && *f > 0.0 && *f <= 1.0)
        .unwrap_or(0.5);
    Ok((
        SurfaceRoughOp {
            twin: None,
            stop_after: None,
            id: op.id.clone(),
            name: op.name.clone(),
            enabled: true,
            targets: op.targets.clone(),
            tool: op.tool.clone(),
            step_down_mm: Some(step_down_mm),
            step_over_fraction: Some(step_over_fraction),
            clearance: ClearanceStrategy::Offset,
            direction: CutDirection::Conventional,
            order: SurfaceOrder::ByLevel,
            leave_radial_mm: op.leave_mm,
            leave_axial_mm: op.leave_mm,
            entry: Entry::Plunge,
            boundary: op.boundary.clone(),
            safe_z_mm: op.safe_z_mm,
            // The terraces are those of the finish's own side.
            face: op.face,
            past_edge_mm: op.past_edge_mm,
            rest_of: None,
        },
        false,
    ))
}

/// True when `p` is in one of `regions`.
fn holds(regions: &[Region], p: Point) -> bool {
    regions.iter().any(|r| r.contains_point(p))
}

/// The area of the ring `points`, mm², signed: above 0 counter-clockwise.
fn signed_area_mm2(points: &[Point]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum::<f64>()
        / 2.0
}

/// `contour` as a pass's points, wound for `direction`: round material
/// the tool is outside of when `material_inside`, else inside a hollow.
fn ring_points(contour: &Contour, material_inside: bool, climb: bool) -> Vec<Point> {
    let flat = contour.polyline().with_arcs_flattened(FLATTEN_MM);
    let mut points: Vec<Point> = flat.vertices().iter().map(|v| v.point()).collect();
    // Climb is clockwise round material the tool is outside of.
    let want_ccw = material_inside != climb;
    if (signed_area_mm2(&points) > 0.0) != want_ccw {
        points.reverse();
    }
    points
}

/// Every outline of `regions` as a pass's points, wound for `climb`;
/// `area_is_material`: the regions are material (an outer outline has
/// it inside), else where the tool is (a hole has it inside).
fn rings_of(regions: &[Region], area_is_material: bool, climb: bool) -> Vec<Vec<Point>> {
    let mut out = Vec::new();
    for region in regions {
        out.push(ring_points(region.outer(), area_is_material, climb));
        for hole in region.holes() {
            out.push(ring_points(hole, !area_is_material, climb));
        }
    }
    out.retain(|ring| ring.len() >= 3);
    out
}

/// A wall pass as laid out, before its heights are read.
#[derive(Debug, Clone)]
struct WallPath {
    /// The level it is at, its place in its part's terraces.
    level: usize,
    points: Vec<Point>,
    closed: bool,
    /// Its box, (low, high).
    low: Point,
    high: Point,
    /// What a closed path encloses, to measure overlap by.
    area: Vec<Region>,
}

impl WallPath {
    fn of(level: usize, points: Vec<Point>, closed: bool) -> Self {
        let mut low = Point::new(f64::INFINITY, f64::INFINITY);
        let mut high = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in &points {
            low = Point::new(low.x.min(p.x), low.y.min(p.y));
            high = Point::new(high.x.max(p.x), high.y.max(p.y));
        }
        let area = if closed {
            let polyline = Polyline::new(
                points.iter().map(|p| Vertex::line(p.x, p.y)).collect(),
                true,
            );
            Contour::new(polyline)
                .ok()
                .and_then(|c| nest(vec![c]).ok())
                .map(|(regions, _)| regions)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Self {
            level,
            points,
            closed,
            low,
            high,
            area,
        }
    }

    /// How much `self` and `other` share (upstream's
    /// `contourOverlapScore`): the larger of their areas' and their
    /// boxes' intersection over union.
    fn overlap(&self, other: &Self) -> f64 {
        let box_area =
            |low: Point, high: Point| (high.x - low.x).max(0.0) * (high.y - low.y).max(0.0);
        let common = box_area(
            Point::new(self.low.x.max(other.low.x), self.low.y.max(other.low.y)),
            Point::new(self.high.x.min(other.high.x), self.high.y.min(other.high.y)),
        );
        let joined = box_area(self.low, self.high) + box_area(other.low, other.high) - common;
        let by_box = if joined > 1e-9 { common / joined } else { 0.0 };
        let by_area = if self.area.is_empty() || other.area.is_empty() || common <= 0.0 {
            0.0
        } else {
            let (a, b) = (
                dc_geometry::area_mm2(&self.area),
                dc_geometry::area_mm2(&other.area),
            );
            let both = dc_geometry::area_mm2(&intersection(
                &self.area,
                &other.area,
                BOUNDARY_TOLERANCE_MM,
            ));
            let union = a + b - both;
            if both > 1e-6 && union > 1e-6 {
                both / union
            } else {
                0.0
            }
        };
        by_box.max(by_area)
    }
}

/// One terrace as the cleanup reads it.
struct Level {
    /// The height its passes are cut at, mm.
    z_mm: f64,
    /// Whether its floor is cleaned: a flat, or the lowest level.
    floor: bool,
    /// Whether it is the operation's floor.
    lowest: bool,
    /// Where the cutter's centre may be, away from the walls: the
    /// level's floor area.
    centre: Vec<Region>,
    /// Where it may be at all at the level.
    allowed: Vec<Region>,
    /// Its wall paths, as laid out.
    walls: Vec<WallPath>,
}

/// What every level of a cleanup is cut with.
struct Plan<'a> {
    surface: &'a Surface,
    /// The rough's axial leave, and the finish's, mm.
    rough_leave_mm: f64,
    leave_mm: f64,
    /// How far the cutter's centre stays from what is protected, mm.
    clear_mm: f64,
    /// Where the finish's cutter may be on the stock.
    on_stock: Vec<Region>,
    /// After a rough: its radius and radial leave, mm.
    rough_clear_mm: Option<f64>,
    climb: bool,
}

impl Plan<'_> {
    /// `terrace` as the cleanup reads it, at its place `index`.
    fn level(&self, index: usize, terrace: &Terrace, walls: bool) -> Level {
        // What the rough protects at the level, inside its boundary.
        let inner = boundary::inset(&terrace.bounds, terrace.deviation_mm + PROTECTED_MARGIN_MM);
        let protected = if inner.is_empty() {
            Vec::new()
        } else {
            difference(&inner, &terrace.clearable, BOUNDARY_TOLERANCE_MM)
        };
        let kept_off = if protected.is_empty() {
            Vec::new()
        } else {
            boundary::grown(&protected, self.clear_mm)
        };
        // After a rough, where it cleared: its centres' area grown by
        // the difference of the two clearances.
        let mut allowed = self.on_stock.clone();
        if let Some(rough_clear_mm) = self.rough_clear_mm {
            let centres = boundary::inset(&terrace.clearable, rough_clear_mm);
            let by_mm = rough_clear_mm - self.clear_mm + REACH_SLACK_MM;
            let reached = |centres: &[Region], by_mm: f64| {
                if by_mm >= 0.0 {
                    boundary::grown(centres, by_mm)
                } else {
                    boundary::inset(centres, -by_mm)
                }
            };
            let mut reach = reached(&centres, by_mm);
            // And what each rest rough of the chain reached there, its
            // own centers grown alike (capability 232).
            for (rest_centres, rest_clear_mm) in &terrace.reached {
                let more = reached(rest_centres, rest_clear_mm - self.clear_mm + REACH_SLACK_MM);
                reach = boundary::united(&[reach, more].concat());
            }
            allowed = if reach.is_empty() || allowed.is_empty() {
                Vec::new()
            } else {
                intersection(&allowed, &reach, BOUNDARY_TOLERANCE_MM)
            };
        }
        let centre = if kept_off.is_empty() || allowed.is_empty() {
            allowed.clone()
        } else {
            difference(&allowed, &kept_off, BOUNDARY_TOLERANCE_MM)
        };
        let mut paths = Vec::new();
        if walls && !allowed.is_empty() {
            let inside = |p: Point| holds(&allowed, p);
            for ring in rings_of(&kept_off, true, self.climb) {
                for (piece, whole) in clipped(&ring, true, &inside) {
                    let piece = spaced(&piece, whole);
                    if piece.len() >= 2 {
                        paths.push(WallPath::of(index, piece, whole));
                    }
                }
            }
        }
        let z_mm =
            (terrace.z_mm - self.rough_leave_mm + self.leave_mm).max(self.surface.floor_z_mm());
        Level {
            z_mm,
            floor: terrace.flat || terrace.lowest,
            lowest: terrace.lowest,
            centre,
            allowed,
            walls: paths,
        }
    }
}

/// The wall paths of `levels` that are cut, each at the deepest level
/// its wall is found at (upstream's `collectCleanupWallPaths`): going
/// down, a path is matched one to one, best first, to the wall it
/// overlaps by [`COLUMN_OVERLAP`] or more, which it then stands for;
/// one that matches none is a new wall. Then a level's closed paths
/// that are one are cut once.
fn deepest_walls(levels: &[Level]) -> Vec<WallPath> {
    let mut columns: Vec<WallPath> = Vec::new();
    for level in levels {
        let mut matches: Vec<(f64, usize, usize)> = Vec::new();
        for (path_index, path) in level.walls.iter().enumerate() {
            for (column_index, column) in columns.iter().enumerate() {
                let score = path.overlap(column);
                if score >= COLUMN_OVERLAP {
                    matches.push((score, path_index, column_index));
                }
            }
        }
        matches.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
        let mut taken_paths = vec![false; level.walls.len()];
        let mut taken_columns = vec![false; columns.len()];
        for (_, path_index, column_index) in matches {
            if taken_paths.get(path_index).copied().unwrap_or(true)
                || taken_columns.get(column_index).copied().unwrap_or(true)
            {
                continue;
            }
            if let (Some(column), Some(path)) =
                (columns.get_mut(column_index), level.walls.get(path_index))
            {
                *column = path.clone();
            }
            if let Some(t) = taken_paths.get_mut(path_index) {
                *t = true;
            }
            if let Some(t) = taken_columns.get_mut(column_index) {
                *t = true;
            }
        }
        for (path, taken) in level.walls.iter().zip(taken_paths) {
            if !taken {
                columns.push(path.clone());
            }
        }
    }
    // A level's closed paths that are one are cut once: closed first,
    // the smaller first.
    columns.sort_by(|a, b| {
        a.level
            .cmp(&b.level)
            .then(b.closed.cmp(&a.closed))
            .then(dc_geometry::area_mm2(&a.area).total_cmp(&dc_geometry::area_mm2(&b.area)))
    });
    let mut kept: Vec<WallPath> = Vec::new();
    for path in columns {
        let same = path.closed
            && kept
                .iter()
                .any(|k| k.level == path.level && k.closed && path.overlap(k) >= SAME_WALL_OVERLAP);
        if !same {
            kept.push(path);
        }
    }
    kept
}

/// The squared distance from `p` to the segment from `a` to `b`.
fn distance_sq(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - (a.x + dx * t)).powi(2) + (p.y - (a.y + dy * t)).powi(2)
}

/// True when `p` is within [`ON_WALL_MM`] of one of `walls`.
fn on_a_wall(walls: &[&WallPath], p: Point) -> bool {
    let near_sq = ON_WALL_MM * ON_WALL_MM;
    walls.iter().any(|wall| {
        if p.x < wall.low.x - ON_WALL_MM
            || p.x > wall.high.x + ON_WALL_MM
            || p.y < wall.low.y - ON_WALL_MM
            || p.y > wall.high.y + ON_WALL_MM
        {
            return false;
        }
        let n = wall.points.len();
        let count = if wall.closed { n } else { n.saturating_sub(1) };
        (0..count).any(
            |i| match (wall.points.get(i), wall.points.get((i + 1) % n.max(1))) {
                (Some(&a), Some(&b)) => distance_sq(p, a, b) <= near_sq,
                _ => false,
            },
        )
    })
}

/// `ring` less its steps that run along one of `walls` (upstream's
/// `splitContourBySuppressedSegments`): the whole ring when none does,
/// else the runs between them, open.
fn off_the_walls(ring: &[Point], walls: &[&WallPath]) -> Vec<(Vec<Point>, bool)> {
    let n = ring.len();
    if walls.is_empty() {
        return vec![(ring.to_vec(), true)];
    }
    let kept: Vec<bool> = (0..n)
        .map(|i| match (ring.get(i), ring.get((i + 1) % n)) {
            (Some(&a), Some(&b)) => {
                let middle = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                !(on_a_wall(walls, middle) && on_a_wall(walls, a) && on_a_wall(walls, b))
            }
            _ => false,
        })
        .collect();
    if kept.iter().all(|&k| k) {
        return vec![(ring.to_vec(), true)];
    }
    let Some(gap) = kept.iter().position(|&k| !k) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    for offset in 1..=n {
        let i = (gap + offset) % n;
        if kept.get(i).copied().unwrap_or(false) {
            if current.is_empty()
                && let Some(&a) = ring.get(i)
            {
                current.push(a);
            }
            if let Some(&b) = ring.get((i + 1) % n) {
                current.push(b);
            }
        } else if !current.is_empty() {
            if current.len() >= 2 {
                out.push((std::mem::take(&mut current), false));
            }
            current.clear();
        }
    }
    if current.len() >= 2 {
        out.push((current, false));
    }
    out
}

/// The passes as they are cut.
struct Passes<'s> {
    cut: Cut<'s>,
    passes: u64,
}

impl Passes<'_> {
    /// The steps of the straight stretch from `a` to `b`, each with the
    /// height the cutter needs anywhere on it, `bound_mm` at least: a
    /// stretch the bound alone holds up is one step, the rest
    /// [`FOLLOW_STEP_MM`] long or less (a Waterline's ring's rule).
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
            let Some(z_mm) = self.cut.probe.lifted_over_mm(p, q)? else {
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
                let middle = Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
                stack.push((middle, q));
                stack.push((p, middle));
            } else {
                let steps = (length_mm / FOLLOW_STEP_MM).ceil().max(1.0);
                let mut from = p;
                let mut step = 1.0;
                while step <= steps {
                    let t = step / steps;
                    let to = if step < steps {
                        Point::new(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t)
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

    /// Cuts the pass `points` (a ring when `closed`) at `bound_mm` and
    /// over the surface: cut down to `allowed`, its heights read,
    /// broken where the cutter would be in kept material, and each
    /// piece entered from where the tool is, by a link inside
    /// `link_area` where one may stay down.
    fn cut_pass(
        &mut self,
        points: &[Point],
        closed: bool,
        bound_mm: f64,
        allowed: &[Region],
        link_area: &[Region],
    ) -> Result<(), CamError> {
        self.passes += 1;
        if self.passes > MAX_PASSES {
            return Err(CamError::SurfaceTooFine {
                op: self.cut.probe.surface.op().clone(),
                what: "cleanup passes",
                count: self.passes,
                limit: MAX_PASSES,
            });
        }
        let inside = |p: Point| holds(allowed, p);
        for (piece, whole) in clipped(points, closed, &inside) {
            let piece = spaced(&piece, whole);
            if piece.len() < 2 {
                continue;
            }
            let count = if whole { piece.len() } else { piece.len() - 1 };
            let mut leaves: Vec<Leaf> = Vec::new();
            for index in 0..count {
                let (Some(&a), Some(&b)) = (piece.get(index), piece.get((index + 1) % piece.len()))
                else {
                    continue;
                };
                if a.distance_to(b) <= 1e-12 {
                    continue;
                }
                self.leaves(a, b, bound_mm, index, &mut leaves)?;
            }
            let mut wraps = whole;
            if let Some(gap) = leaves.iter().position(|leaf| leaf.z_mm.is_none()) {
                if wraps {
                    leaves.rotate_left(gap);
                }
                wraps = false;
            }
            for group in leaves.split(|leaf| leaf.z_mm.is_none()) {
                if group.is_empty() {
                    continue;
                }
                let mut heights = leaf_points(self.cut.probe.surface, group, wraps);
                if wraps {
                    heights.pop();
                }
                if heights.len() < 2 {
                    continue;
                }
                let kept = self
                    .cut
                    .probe
                    .surface
                    .kept()
                    .split_polyline(&heights, wraps, None);
                for run in kept {
                    self.cut_piece(&run.points, run.closed, link_area)?;
                }
            }
        }
        Ok(())
    }

    /// Cuts `points`, a piece of a pass with its heights (`closed`: a
    /// whole ring, entered at its point nearest the tool and cut round
    /// to it again).
    fn cut_piece(
        &mut self,
        points: &[Point3],
        closed: bool,
        link_area: &[Region],
    ) -> Result<(), CamError> {
        if points.len() < 2 {
            return Ok(());
        }
        let ordered = match (closed, self.cut.at) {
            (true, Some(at)) => entered_nearest(points, at.xy()),
            (true, None) => points.iter().chain(points.first()).copied().collect(),
            (false, _) => points.to_vec(),
        };
        let Some((&first, rest)) = ordered.split_first() else {
            return Ok(());
        };
        let inside = |p: Point| holds(link_area, p);
        let already = self.cut.at.is_some_and(|at| {
            (at.x - first.x).hypot(at.y - first.y) <= 1e-6 && (at.z - first.z).abs() <= 1e-9
        });
        if !already {
            self.cut.enter(&inside, first)?;
        }
        for &p in rest {
            self.cut.cut_to(p);
        }
        let moves = u64::try_from(self.cut.moves.len()).unwrap_or(u64::MAX);
        if moves > MAX_POINTS {
            return Err(CamError::SurfaceTooFine {
                op: self.cut.probe.surface.op().clone(),
                what: "toolpath points",
                count: moves,
                limit: MAX_POINTS,
            });
        }
        Ok(())
    }
}

/// The nearest of `paths` to `at`, by its first point when open and any
/// of its points when closed; the first when the tool is nowhere yet.
fn nearest(paths: &[(Vec<Point>, bool)], at: Option<Point3>) -> usize {
    let Some(at) = at else {
        return 0;
    };
    let at = at.xy();
    let reach = |(points, closed): &(Vec<Point>, bool)| {
        if *closed {
            points
                .iter()
                .map(|p| p.distance_to(at))
                .fold(f64::INFINITY, f64::min)
        } else {
            points.first().map_or(f64::INFINITY, |p| p.distance_to(at))
        }
    };
    paths
        .iter()
        .enumerate()
        .min_by(|a, b| reach(a.1).total_cmp(&reach(b.1)).then(a.0.cmp(&b.0)))
        .map_or(0, |(i, _)| i)
}

/// [`generate`], before a defect it finds names `op`.
#[allow(
    clippy::too_many_lines,
    reason = "one cleanup from its checks to its moves, in upstream's order"
)]
fn clean(
    project: &Project,
    op: &SurfaceFinishOp,
    cell_mm: f64,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    let Some(asked) = asked(op) else {
        return Ok((Toolpath::default(), Vec::new()));
    };
    let setup = Setup::of(project, op)?;
    check_cutter(op, setup.tool, asked)?;
    let surface = Surface::of_finish(project, op)?;
    if !surface.warnings().is_empty() {
        return Ok((Toolpath::default(), Vec::new()));
    }
    let (nearest_rough, after_a_rough) = source_rough(project, op)?;
    let (parts, rough_radius_mm) = rough::terraces(project, &nearest_rough)?;
    // A rest rough's terraces are its chain's first rough's, and so are
    // the leaves and the radius they were made with.
    let rough_op = rough::root_of(project, &nearest_rough)?;
    let mut warnings: Vec<Warning> = Vec::new();
    if !after_a_rough {
        // The rough's own warnings are its; these are the finish's.
        for warning in parts.iter().flatten().flat_map(|t| t.warnings.iter()) {
            if !warnings.contains(warning) {
                warnings.push(warning.clone());
            }
        }
    }

    let (fine, _) = surface.refined(cell_mm)?;
    let radius_mm = setup.tip.radius_mm();
    let leave_mm = op.leave_mm;
    let clear_mm = radius_mm + leave_mm + stand_off_mm(fine.fine_cell_mm());
    let stock = boundary::inset(&boundary::stock_area(project), radius_mm);
    let on_stock = if stock.is_empty() {
        Vec::new()
    } else {
        intersection(surface.domain(), &stock, BOUNDARY_TOLERANCE_MM)
    };
    let plan = Plan {
        surface: &surface,
        rough_leave_mm: rough_op.leave_axial_mm,
        leave_mm,
        clear_mm,
        on_stock,
        rough_clear_mm: after_a_rough.then_some(rough_radius_mm + rough_op.leave_radial_mm),
        climb: op.direction == FinishDirection::Climb,
    };
    let spacing_mm = setup.spacing_mm;
    let mut passes = Passes {
        cut: Cut {
            probe: Probe {
                surface: &surface,
                fine,
                models: None,
                leave_mm,
                cells_a_read: 1,
                cells_left: MAX_CELL_READS,
            },
            rates: setup.rates,
            safe_z_mm: setup.thickness_mm + op.safe_z_mm,
            cell_mm: limited_cell_mm(surface.area(), cell_mm),
            spacing_mm,
            slope: None,
            moves: Vec::new(),
            at: None,
            lowest_mm: f64::INFINITY,
        },
        passes: 0,
    };

    for terraces in &parts {
        let levels: Vec<Level> = terraces
            .iter()
            .enumerate()
            .map(|(index, terrace)| plan.level(index, terrace, asked.walls))
            .collect();
        let walls = deepest_walls(&levels);

        // The floors, from the deepest up: what a deeper floor covers
        // is that floor's.
        let mut floors: Vec<Vec<Region>> = vec![Vec::new(); levels.len()];
        if asked.floors {
            let footprint = surface.outline();
            let mut covered: Vec<Region> = Vec::new();
            for (index, level) in levels.iter().enumerate().rev() {
                if !level.floor || level.centre.is_empty() {
                    continue;
                }
                let residual = if covered.is_empty() {
                    level.centre.clone()
                } else {
                    difference(&level.centre, &covered, BOUNDARY_TOLERANCE_MM)
                };
                covered = boundary::united(&[covered, level.centre.clone()].concat());
                // At the floor of a recess, the recess's floor is the
                // terrace's too.
                let recess: Vec<Region> = if level.lowest {
                    surface
                        .reach
                        .pockets
                        .iter()
                        .flat_map(|(_, area)| area.iter().cloned())
                        .collect()
                } else {
                    Vec::new()
                };
                let touches = |region: &Region| {
                    let one = std::slice::from_ref(region);
                    let on = |area: &[Region]| {
                        !area.is_empty()
                            && dc_geometry::area_mm2(&intersection(
                                one,
                                area,
                                BOUNDARY_TOLERANCE_MM,
                            )) > 1e-6
                    };
                    on(footprint) || on(&recess)
                };
                let terrace: Vec<Region> = residual.into_iter().filter(|r| touches(r)).collect();
                // Rings a spacing apart, counted before they are made.
                let mut rings = 0_u64;
                for region in &terrace {
                    let across = region
                        .outer()
                        .polyline()
                        .bounds()
                        .map_or(0.0, |b| (b.max.x - b.min.x).min(b.max.y - b.min.y));
                    rings = rings.saturating_add(super::parallel::count_of(
                        (across / 2.0 / spacing_mm).ceil() + 1.0,
                    ));
                }
                if rings > MAX_PASSES {
                    return Err(CamError::SurfaceTooFine {
                        op: op.id.clone(),
                        what: "cleanup passes",
                        count: rings,
                        limit: MAX_PASSES,
                    });
                }
                if let Some(slot) = floors.get_mut(index) {
                    *slot = terrace;
                }
            }
        }

        // Top down: at each level its walls, then its floor.
        for (index, level) in levels.iter().enumerate() {
            let here: Vec<&WallPath> = walls.iter().filter(|w| w.level == index).collect();
            let floor = floors.get(index).map_or(&[][..], Vec::as_slice);
            if here.is_empty() && floor.is_empty() {
                continue;
            }
            passes.cut.retract();
            let link_area = boundary::grown(&level.centre, LINK_SLACK_MM);
            // Closed walls first, then open ones, each nearest.
            let mut closed_walls: Vec<(Vec<Point>, bool)> = here
                .iter()
                .filter(|w| w.closed)
                .map(|w| (w.points.clone(), true))
                .collect();
            let mut open_walls: Vec<(Vec<Point>, bool)> = here
                .iter()
                .filter(|w| !w.closed)
                .map(|w| (w.points.clone(), false))
                .collect();
            for group in [&mut closed_walls, &mut open_walls] {
                while !group.is_empty() {
                    let pick = nearest(group, passes.cut.at);
                    let (points, closed) = group.remove(pick.min(group.len() - 1));
                    passes.cut_pass(&points, closed, level.z_mm, &level.allowed, &link_area)?;
                }
            }
            if floor.is_empty() {
                continue;
            }
            let mut rings: Vec<(Vec<Point>, bool)> = Vec::new();
            for region in floor {
                let one = std::slice::from_ref(region);
                for ring in rings_of(one, false, plan.climb) {
                    rings.extend(off_the_walls(&ring, &here));
                }
                let mut k = 1.0_f64;
                loop {
                    let inner = boundary::inset(one, k * spacing_mm);
                    if inner.is_empty() {
                        break;
                    }
                    for ring in rings_of(&inner, false, plan.climb) {
                        rings.push((ring, true));
                    }
                    k += 1.0;
                    let count = u64::try_from(rings.len()).unwrap_or(u64::MAX);
                    if count > MAX_PASSES {
                        return Err(CamError::SurfaceTooFine {
                            op: op.id.clone(),
                            what: "cleanup passes",
                            count,
                            limit: MAX_PASSES,
                        });
                    }
                }
            }
            while !rings.is_empty() {
                let pick = nearest(&rings, passes.cut.at);
                let (points, closed) = rings.remove(pick.min(rings.len() - 1));
                passes.cut_pass(&points, closed, level.z_mm, &level.allowed, &link_area)?;
            }
        }
    }
    passes.cut.retract();
    let toolpath = Toolpath {
        moves: passes.cut.moves,
    };
    // Every pass is inside the stock less the radius: a defect else.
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
