// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/finishSurfaceConstantScallop.ts
//   (generateFinishSurfaceConstantScallop: the spacing, the resolution
//   refusal, the cutter-location grid, the domain's outline as the
//   first pass, the lifting and its breaks, the order for travel, the
//   presentation of a pass to the cutter, the link's reach)
//   src/engine/toolpaths/finishSurface.ts (the order of the checks, the
//   final retract)

//! Surface Finish with the Constant scallop strategy
//! (`docs/specs/phase-7/design.md`, "Surface Finish: Waterline and
//! Constant scallop"): passes a spacing apart **along the surface**, so
//! the ridges between them are as high on a slope as on a flat
//! (capability 144). A Parallel finish spaces its passes in plan, so on
//! a slope at `θ` they are `spacing / cos θ` apart along it and its
//! ridges grow with the square of that.
//!
//! # What is cut
//!
//! 1. *The spacing*: from the scallop height for a ball, else the
//!    stepover, as a Parallel finish's ([`Setup`]). *The cell*: an
//!    eighth of the tool's radius or half the spacing, whichever is
//!    finer, never under [`super::MIN_SURFACE_CELL_MM`]
//!    ([`asked_cell_mm`]). A grid that must be coarser than the spacing
//!    to stay within [`super::MAX_SURFACE_CELLS`] is refused
//!    ([`CamError::ScallopSpacingTooFine`]), before any work.
//! 2. *The cutter-location grid* ([`ClGrid`]): the surface's own grid
//!    ([`Surface::grid`]), each cell its middle, valid where the
//!    cutter's centre may cut there (the domain, on the stock, and with
//!    a slope range in it), with the height of the cutter's tip there.
//!    The stock to leave, the same everywhere, is left out of it: a
//!    field is the same whatever is left. The height is upstream's kernel
//!    (`slope::location_mm`, each cell under the cutter weighed at its
//!    middle).
//! 3. *The field* ([`super::field`]): every valid cell's distance along
//!    that surface from the edge of where the cutter may cut, and the
//!    curves at every multiple of the spacing.
//! 4. *The passes*: the domain's own outline, a hair inside it
//!    ([`EDGE_IN_MM`]), at level 0, then the field's curves, by level,
//!    lowest point and length. Each is cut down to where the cutter's
//!    centre may be and the slope range lets it cut; it breaks there.
//! 5. *Heights*: each pass is followed every [`FOLLOW_STEP_MM`] as a
//!    Parallel pass is, every point as high as the cutter must be on
//!    the steps either side of it with the stock to leave
//!    ([`Refined::drop_over_mm`]), and at or above the floor there:
//!    no straight move is under the surface anywhere along it. A pass
//!    breaks where the cutter is over nothing, where the floor changes
//!    (a tab's), where it would stand on a floor that is not the
//!    models' own (a Pocket's, or the stock's bottom), which cuts
//!    nothing, and where its body would be in kept material
//!    ([`super::Kept::split_polyline`]). It is never lifted over any
//!    of them.
//! 6. *Order*: from the first pass in that order, the pass with a point
//!    nearest the tool next, in space (upstream's nearest point); an
//!    open pass is entered at its start only, so it keeps its
//!    direction. A closed pass is entered at its point nearest the
//!    tool. *Links* are Parallel's ([`Cut::enter`]), reaching
//!    [`LINK_REACH_IN_SPACINGS`] spacings, upstream's.
//! 7. *Direction*, re-derived for Y-up (below).
//!
//! # Changed from upstream
//!
//! - *The heights are the drop's on the fine cells*, read over every
//!   step of a pass, where upstream reads its grid at the pass's
//!   points; the field's grid is only where the passes lie.
//! - *The domain's outline is cut a hair inside it*, and with the
//!   stock's edge (less the cutter's radius) a part of it: the cutter
//!   stays on the stock.
//! - *Open passes keep their direction.* Upstream turns an open piece
//!   round when its far end is nearer, so Climb and Conventional hold
//!   only on closed curves; here the piece is entered at its start, and
//!   the pass that is picked next is the one whose entry is nearest.
//! - *With a slope range*, the range's own edge is not cut as a pass:
//!   the field's seeds are there and its first curve a spacing in.
//!   Upstream's domain is a polygon with the range's edge in it, cut as
//!   its level 0.
//! - *Errors, not warnings*: a spacing finer than the cell, and a
//!   stepover out of range, are refused (capability 148). Upstream's
//!   `constantScallopEmpty` is [`Warning::SurfaceSlopeEmpty`] with a
//!   slope range, [`CamError::SurfaceEmptyBoundary`] when the boundary
//!   leaves nowhere, and [`Warning::SurfaceNoDepth`] when every pass
//!   stands on a floor that is not the models' or in kept material.
//! - *Bounded* ([`Limits`]): the field's cells, its curves and their
//!   points, the heights read along the passes, and the moves.
//! - *A descending move is fed so it falls no faster than the plunge
//!   rate* (S26).
//!
//! # Y-up
//!
//! A pass of the field has the side farther from the domain's edge on
//! its left ([`super::field`]), and the domain's outline is wound with
//! the domain on its left (`dc_geometry` winds outers counter-clockwise
//! and holes clockwise). Upstream treats each curve as one the tool is
//! inside, material beyond it toward the edge. For a spindle turning
//! clockwise seen from above, climb milling has the material on the
//! tool's right (`waterline.rs`, `parallel.rs`): so **Climb keeps the
//! farther side on the left**, every curve as it is wound, which is
//! counter-clockwise round the middle of a dome; Conventional is the
//! reverse.

use super::field::{self, ClGrid, LevelSet, MAX_CONTOUR_POINTS, MAX_FIELD_CELLS, TooMany};
use super::parallel::{
    Cut, DOMAIN_SLACK_MM, FOLLOW_STEP_MM, MAX_CELL_READS, MAX_HEIGHTS, MAX_POINTS, Probe, Setup,
    count_of,
};
use super::waterline::{Leaf, clipped, entered_nearest, leaf_points, sloped, spaced};
use super::{MIN_SURFACE_CELL_MM, Refined, SlopeRange, Surface, boundary};
use crate::context::OpContext;
use crate::error::CamError;
use crate::toolpath::Toolpath;
use crate::warning::Warning;
use dc_geometry::{EPS_MM, Point, Point3, Rect, intersection};
use dc_project::{FinishDirection, Project, SurfaceFinishOp, ToolKind};

/// How far a keep-down link may reach, in spacings (upstream's
/// `LINK_REACH_IN_SPACINGS`). Adjacent curves are a spacing apart; a
/// link is safe by its test, not its length.
pub(super) const LINK_REACH_IN_SPACINGS: f64 = 12.0;

/// How far inside the domain its outline is cut, mm: the flattening of
/// its arcs ([`EDGE_FLATTEN_MM`]) and the booleans' tolerance, inside.
const EDGE_IN_MM: f64 = 0.005;

/// The arcs of the domain's outline are cut as chords this near them,
/// mm.
const EDGE_FLATTEN_MM: f64 = 0.001;

/// How far under the floor the cutter may stand and be standing on it,
/// mm (upstream's `UNMACHINABLE_SURFACE_EPSILON`).
const UNMACHINABLE_MM: f64 = 1e-6;

/// Floors that differ by more than this are two, mm (upstream's
/// `splitSurfaceSegmentOnFloorChange`).
const FLOOR_CHANGE_MM: f64 = 1e-9;

/// Two segments of a curve whose directions differ by less than this,
/// in radians, are in line.
const IN_LINE: f64 = 1e-9;

/// How far a pass may run from its field curve in plan, mm (slice 21):
/// a curve's points are where it crosses the field's cells, each a few
/// hundredths of a millimetre on from the last and most in line, and
/// every point is a move. Points within this of the chord between the
/// points kept either side are left out ([`simplified`]). Two passes
/// then lie at most 0.004 mm nearer or farther apart than their curves,
/// half a percent of a 0.8 mm spacing, and the field's curves are only
/// as exact as its cells, a hundred times coarser. The heights are read
/// over the chords themselves, as over any pass, so no move is under the
/// surface for it.
const CURVE_TOLERANCE_MM: f64 = 0.002;

/// Less than any program writes a height to, mm: a tool this little
/// above where a pass starts is already there.
const UNWRITTEN_MM: f64 = 1e-4;

/// Most curves one finish may cut: as many as a Parallel finish's
/// passes ([`super::parallel::MAX_PASSES`]).
pub(super) const MAX_CONTOURS: u64 = 100_000;

/// What bounds a Constant scallop's work.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    /// Most cells of its field ([`MAX_FIELD_CELLS`]).
    pub field_cells: u64,
    /// Most curves ([`MAX_CONTOURS`]).
    pub contours: u64,
    /// Most points of the curves ([`MAX_CONTOUR_POINTS`]).
    pub contour_points: u64,
    /// Most heights read along the passes ([`MAX_HEIGHTS`]).
    pub heights: u64,
    /// Most moves ([`MAX_POINTS`]).
    pub points: u64,
}

impl Limits {
    /// The limits every operation is held to.
    pub(super) const DEFAULT: Self = Self {
        field_cells: MAX_FIELD_CELLS,
        contours: MAX_CONTOURS,
        contour_points: MAX_CONTOUR_POINTS,
        heights: MAX_HEIGHTS,
        points: MAX_POINTS,
    };
}

/// The cell a Constant scallop finish asks its surface for, mm: an
/// eighth of the tool's radius or half the spacing, whichever is finer,
/// and never under [`MIN_SURFACE_CELL_MM`] (design, "Sampling"; upstream
/// asks `min(R / 5, spacing)`).
#[must_use]
pub(super) fn asked_cell_mm(radius_mm: f64, spacing_mm: f64) -> f64 {
    (radius_mm / 8.0)
        .min(spacing_mm / 2.0)
        .max(MIN_SURFACE_CELL_MM)
}

/// The toolpath of Constant scallop Surface Finish `op` on `project`;
/// see [`super::generate_surface_finish`].
pub(super) fn generate(
    project: &Project,
    op: &SurfaceFinishOp,
) -> Result<(Toolpath, Vec<Warning>), CamError> {
    traced(project, op, &Limits::DEFAULT).map(|(toolpath, warnings, _)| (toolpath, warnings))
}

/// A pass as it was cut.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    /// Its points are where the toolpath's moves `first..=last` end.
    pub first: usize,
    pub last: usize,
    /// Whether it is a whole curve.
    pub closed: bool,
    /// Which multiple of the spacing it is at: 0 for the domain's
    /// outline.
    pub level: u32,
}

/// [`generate`] held to `limits`, with the passes its toolpath is made
/// of, in the order they were cut: everything between two is a link or
/// a retract.
pub(super) fn traced(
    project: &Project,
    op: &SurfaceFinishOp,
    limits: &Limits,
) -> Result<(Toolpath, Vec<Warning>, Vec<Piece>), CamError> {
    finish(project, op, limits).map_err(|e| e.for_op(&op.id))
}

/// The cell Constant scallop `op` asks its surface for, mm; see
/// [`super::surface_finish_cell_mm`].
pub(super) fn asked_cell_of(project: &Project, op: &SurfaceFinishOp) -> Result<f64, CamError> {
    let asked = || -> Result<f64, CamError> {
        refuse_unbuilt(op)?;
        let setup = Setup::of(project, op)?;
        Ok(asked_cell_mm(setup.tip.radius_mm(), setup.spacing_mm))
    };
    asked().map_err(|e| e.for_op(&op.id))
}

/// Refuses what of `op` a Constant scallop does not do: cutting both
/// ways, which its passes have no sense of. It is not passed over. The
/// cleanup after roughing is cut before the passes (`super::cleanup`).
fn refuse_unbuilt(op: &SurfaceFinishOp) -> Result<(), CamError> {
    if op.direction == FinishDirection::BothWays {
        return Err(CamError::SurfaceScallopDirection { op: op.id.clone() });
    }
    Ok(())
}

/// A pass as it is laid out, before its heights are read.
#[derive(Debug, Clone)]
struct Planned {
    points: Vec<Point>,
    closed: bool,
    level: u32,
}

impl Planned {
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

/// A pass with its heights, before it is put in order.
#[derive(Debug, Clone)]
struct Lifted {
    points: Vec<Point3>,
    closed: bool,
    level: u32,
    /// The box round its points, for the search for the nearest.
    low: Point3,
    high: Point3,
}

impl Lifted {
    fn of(points: Vec<Point3>, closed: bool, level: u32) -> Self {
        let mut low = Point3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut high = Point3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in &points {
            low = Point3::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
            high = Point3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
        }
        Self {
            points,
            closed,
            level,
            low,
            high,
        }
    }

    /// The square of the least distance from `at` to the box round it.
    fn box_distance_sq(&self, at: Point3) -> f64 {
        let gap = |v: f64, lo: f64, hi: f64| (lo - v).max(v - hi).max(0.0);
        let (dx, dy, dz) = (
            gap(at.x, self.low.x, self.high.x),
            gap(at.y, self.low.y, self.high.y),
            gap(at.z, self.low.z, self.high.z),
        );
        dx * dx + dy * dy + dz * dz
    }

    /// The square of the distance from `at` to the nearest point the
    /// pass may be entered at: any of a closed pass's, an open pass's
    /// first.
    fn entry_distance_sq(&self, at: Point3) -> f64 {
        let sq = |p: &Point3| (p.x - at.x).powi(2) + (p.y - at.y).powi(2) + (p.z - at.z).powi(2);
        if self.closed {
            self.points.iter().map(sq).fold(f64::INFINITY, f64::min)
        } else {
            self.points.first().map_or(f64::INFINITY, sq)
        }
    }
}

/// [`traced`], before a defect it finds names `op`.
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
    let range = SlopeRange::of(&op.id, op.slope_min_deg, op.slope_max_deg)?;
    let radius_mm = setup.tip.radius_mm();
    let spacing_mm = setup.spacing_mm;
    let surface = Surface::of_finish(project, op)?;
    let asked_mm = asked_cell_mm(radius_mm, spacing_mm);
    let cell_mm = super::limited_cell_mm(surface.area(), asked_mm);
    if cell_mm > spacing_mm + 1e-9 {
        return Err(CamError::ScallopSpacingTooFine {
            op: op.id.clone(),
            spacing_mm,
            cell_mm,
        });
    }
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
    let stock = &project.stock;
    let on_stock = Rect {
        min: Point::new(radius_mm, radius_mm),
        max: Point::new(stock.width_mm - radius_mm, stock.height_mm - radius_mm),
    };
    let nowhere = || CamError::SurfaceEmptyBoundary { op: op.id.clone() };
    if !(on_stock.max.x > on_stock.min.x && on_stock.max.y > on_stock.min.y) {
        return Err(nowhere());
    }

    // 1: the surface's own grid, the slope range on it, and the fine
    // cells over it.
    let (grid, reduced) = surface.grid(asked_mm)?;
    let empty_range = |mut warnings: Vec<Warning>, range: SlopeRange| {
        warnings.push(Warning::SurfaceSlopeEmpty {
            op: op.id.clone(),
            slope_min_deg: range.min_deg(),
            slope_max_deg: range.max_deg(),
        });
        Ok((Toolpath::default(), warnings, Vec::new()))
    };
    let slope = match range {
        Some(range) => {
            let slope = surface.slope_domain_on(&grid, range)?;
            if slope.is_empty() {
                warnings.extend(reduced);
                return empty_range(warnings, range);
            }
            Some(slope)
        }
        None => None,
    };
    warnings.extend(reduced);
    let inside = |p: Point, slack_mm: f64| {
        p.x >= on_stock.min.x - slack_mm
            && p.x <= on_stock.max.x + slack_mm
            && p.y >= on_stock.min.y - slack_mm
            && p.y <= on_stock.max.y + slack_mm
            && surface.domain_holds(p, slack_mm)
    };

    // 2: the cutter-location grid. A height reads every cell of the
    // grid under the cutter, as a slope's does: bounded before it is
    // read.
    let cells_a_read = count_of((2.0 * (radius_mm + cell_mm) / cell_mm).ceil() + 1.0)
        .saturating_pow(2)
        .max(1);
    let too_fine = |what: &'static str, count: u64, limit: u64| CamError::SurfaceTooFine {
        op: op.id.clone(),
        what,
        count,
        limit,
    };
    let (nx, ny) = (grid.nx(), grid.ny());
    let mut valid = Vec::with_capacity(nx as usize * ny as usize);
    let mut cl = ClGrid {
        origin: grid.origin(),
        cell_mm: grid.cell_mm(),
        nx,
        ny,
        z_mm: Vec::new(),
        valid: Vec::new(),
    };
    for j in 0..ny {
        for i in 0..nx {
            let p = cl.middle(i, j);
            valid.push(inside(p, 0.0) && slope.as_ref().is_none_or(|s| s.contains(p)));
        }
    }
    let valid_cells = u64::try_from(valid.iter().filter(|v| **v).count()).unwrap_or(u64::MAX);
    if valid_cells > limits.field_cells {
        return Err(too_fine(
            "distance field cells",
            valid_cells,
            limits.field_cells,
        ));
    }
    let field_reads = valid_cells.saturating_mul(cells_a_read);
    if field_reads > MAX_CELL_READS {
        return Err(too_fine("surface samples", field_reads, MAX_CELL_READS));
    }
    let tip = setup.tip;
    let mut z_mm = Vec::with_capacity(valid.len());
    for j in 0..ny {
        for i in 0..nx {
            let at = j as usize * nx as usize + i as usize;
            let z = if valid.get(at).copied().unwrap_or(false) {
                super::slope::location_mm(&grid, &tip, cl.middle(i, j))
            } else {
                None
            };
            if z.is_none()
                && let Some(v) = valid.get_mut(at)
            {
                *v = false;
            }
            z_mm.push(z.unwrap_or(f64::NAN));
        }
    }
    cl.z_mm = z_mm;
    cl.valid = valid;

    // 3: the field and its curves.
    let refused = |e: TooMany| too_fine(e.what, e.count, e.limit);
    let curves: Vec<LevelSet> =
        match field::distance_field(cl, limits.field_cells).map_err(refused)? {
            Some(field) => {
                field::level_sets(&field, spacing_mm, limits.contour_points).map_err(refused)?
            }
            None => Vec::new(),
        };

    // 4: the passes, the domain's outline first.
    let climb = op.direction == FinishDirection::Climb;
    let mut planned: Vec<Planned> = Vec::new();
    let on_stock_area = boundary::inset(&boundary::stock_area(project), radius_mm);
    let edge = boundary::inset(
        &intersection(
            surface.domain(),
            &on_stock_area,
            boundary::BOUNDARY_TOLERANCE_MM,
        ),
        EDGE_IN_MM,
    );
    let mut outlines: Vec<Planned> = Vec::new();
    for region in &edge {
        for contour in std::iter::once(region.outer()).chain(region.holes().iter()) {
            let flat = contour.polyline().with_arcs_flattened(EDGE_FLATTEN_MM);
            // Wound with the domain on the left: Climb as it is.
            let mut points: Vec<Point> = flat.vertices().iter().map(|v| v.point()).collect();
            if !climb {
                points.reverse();
            }
            outlines.push(Planned {
                points,
                closed: true,
                level: 0,
            });
        }
    }
    sort_planned(&mut outlines);
    planned.extend(outlines);
    for curve in curves {
        let mut points = simplified(&curve.points, curve.closed, CURVE_TOLERANCE_MM);
        if !climb {
            points.reverse();
        }
        planned.push(Planned {
            points,
            closed: curve.closed,
            level: curve.level,
        });
    }
    let contours = u64::try_from(planned.len()).unwrap_or(u64::MAX);
    if contours > limits.contours {
        return Err(too_fine("contours", contours, limits.contours));
    }
    // Cut down to where the cutter may be and the slope range lets it.
    let mut runs: Vec<Planned> = Vec::new();
    for pass in planned {
        for (piece, whole) in clipped(&pass.points, pass.closed, &|p| inside(p, 0.0)) {
            let piece = spaced(&piece, whole);
            if piece.len() < 2 {
                continue;
            }
            match &slope {
                None => runs.push(Planned {
                    points: piece,
                    closed: whole,
                    level: pass.level,
                }),
                Some(slope) => {
                    for (points, closed) in sloped(&piece, whole, slope) {
                        runs.push(Planned {
                            points,
                            closed,
                            level: pass.level,
                        });
                    }
                }
            }
        }
    }
    let length_mm: f64 = runs.iter().map(Planned::length_mm).sum();
    let reads = count_of((length_mm / FOLLOW_STEP_MM).ceil());
    if reads > limits.heights {
        return Err(too_fine("heights along its passes", reads, limits.heights));
    }
    let cells = reads.saturating_mul(cells_a_read);
    if cells > MAX_CELL_READS.saturating_sub(field_reads) {
        return Err(too_fine(
            "surface samples",
            cells.saturating_add(field_reads),
            MAX_CELL_READS,
        ));
    }
    if runs.is_empty() {
        if let Some(range) = range {
            return empty_range(warnings, range);
        }
        return Err(nowhere());
    }

    // 5: their heights.
    let fine = Refined::new(&surface, &grid);
    let safe_z_mm = setup.thickness_mm + op.safe_z_mm;
    let mut cut = Cut {
        probe: Probe {
            surface: &surface,
            fine,
            models: None,
            leave_mm: op.leave_mm,
            cells_a_read,
            cells_left: MAX_CELL_READS.saturating_sub(field_reads),
        },
        rates: setup.rates,
        safe_z_mm,
        cell_mm,
        // A link reaches two of `Cut`'s spacings.
        spacing_mm: spacing_mm * LINK_REACH_IN_SPACINGS / 2.0,
        slope: slope.as_ref(),
        moves: Vec::new(),
        at: None,
        lowest_mm: f64::INFINITY,
    };
    // The floor is above the models' own bottom: a Pocket's, or the
    // stock's. A pass breaks where its cutter would stand on it.
    let other_floor = surface.floor_z_mm() > lowest_mm + EPS_MM;
    let mut lifted: Vec<Lifted> = Vec::new();
    for run in &runs {
        for (points, closed) in lift(&mut cut, run, other_floor)? {
            for piece in surface.kept().split_polyline(&points, closed, None) {
                if piece.points.len() >= 2 {
                    lifted.push(Lifted::of(piece.points, piece.closed, run.level));
                }
            }
        }
    }

    // 6: in order, and cut.
    let mut pieces: Vec<Piece> = Vec::new();
    let mut used = vec![false; lifted.len()];
    let link_inside = |p: Point| inside(p, DOMAIN_SLACK_MM);
    for _ in 0..lifted.len() {
        let Some(next) = nearest(&lifted, &used, cut.at) else {
            break;
        };
        if let Some(u) = used.get_mut(next) {
            *u = true;
        }
        let Some(pass) = lifted.get(next) else {
            break;
        };
        let ordered = match (pass.closed, cut.at) {
            (true, Some(at)) => entered_nearest(&pass.points, at.xy()),
            (true, None) => pass
                .points
                .iter()
                .chain(pass.points.first())
                .copied()
                .collect::<Vec<Point3>>(),
            (false, _) => pass.points.clone(),
        };
        let Some((&first, rest)) = ordered.split_first() else {
            continue;
        };
        let already = cut.at.is_some_and(|at| {
            (at.x - first.x).hypot(at.y - first.y) <= 1e-6
                && at.z >= first.z
                && at.z - first.z < UNWRITTEN_MM
        });
        if !already {
            cut.enter(&link_inside, first)?;
        }
        let first_move = cut.moves.len().saturating_sub(1);
        for &p in rest {
            cut.cut_to(p);
        }
        pieces.push(Piece {
            first: first_move,
            last: cut.moves.len().saturating_sub(1),
            closed: pass.closed,
            level: pass.level,
        });
        let moves = u64::try_from(cut.moves.len()).unwrap_or(u64::MAX);
        if moves > limits.points {
            return Err(too_fine("toolpath points", moves, limits.points));
        }
    }
    cut.retract();

    let lowest_cut_mm = cut.lowest_mm;
    let toolpath = Toolpath { moves: cut.moves };
    if toolpath.moves.is_empty() {
        // Every pass stood on a floor that is not the models' own, or
        // was in kept material.
        warnings.push(Warning::SurfaceNoDepth {
            op: op.id.clone(),
            floor_z_mm: surface.floor_z_mm(),
            top_z_mm: surface.model_top_z_mm().min(surface.stock_top_z_mm()),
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

/// `passes` in upstream's planned order: by their lowest point, in Y
/// and then in X, closed before open, then by their count of points.
fn sort_planned(passes: &mut [Planned]) {
    let lowest = |points: &[Point]| {
        points
            .iter()
            .copied()
            .min_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)))
            .unwrap_or_default()
    };
    passes.sort_by(|a, b| {
        let (pa, pb) = (lowest(&a.points), lowest(&b.points));
        a.level
            .cmp(&b.level)
            .then(pa.y.total_cmp(&pb.y))
            .then(pa.x.total_cmp(&pb.x))
            .then(b.closed.cmp(&a.closed))
            .then(a.points.len().cmp(&b.points.len()))
    });
}

/// The pass of `lifted` not yet `used` to cut next, for a tool at `at`:
/// the first in order when the tool is nowhere yet, else the one with
/// the entry nearest it in space ([`Lifted::entry_distance_sq`]), the
/// first in order of two as near (upstream's `orderForTravel`). A pass
/// whose box is no nearer than the best found is not looked into.
fn nearest(lifted: &[Lifted], used: &[bool], at: Option<Point3>) -> Option<usize> {
    let unused = |index: &usize| !used.get(*index).copied().unwrap_or(true);
    let Some(at) = at else {
        return (0..lifted.len()).find(unused);
    };
    let mut best: Option<(f64, usize)> = None;
    for (index, pass) in lifted.iter().enumerate() {
        if !unused(&index) {
            continue;
        }
        if best.is_some_and(|(d, _)| pass.box_distance_sq(at) >= d) {
            continue;
        }
        let d = pass.entry_distance_sq(at);
        if best.is_none_or(|(b, _)| d < b) {
            best = Some((d, index));
        }
    }
    best.map(|(_, index)| index)
}

/// `run` with its heights: followed every [`FOLLOW_STEP_MM`] or less,
/// each point as high as the cutter must be on the steps either side of
/// it with the stock to leave, and at or above the floor
/// ([`leaf_points`]). Broken where the cutter is over nothing of the
/// surface's area, where the floor changes, and, when `other_floor`,
/// where the cutter would stand on the floor: each piece with whether
/// it is the whole curve.
fn lift(
    cut: &mut Cut<'_>,
    run: &Planned,
    other_floor: bool,
) -> Result<Vec<(Vec<Point3>, bool)>, CamError> {
    let surface = cut.probe.surface;
    let floor_mm = surface.floor_z_mm();
    let leave_mm = cut.probe.leave_mm;
    let count = if run.closed {
        run.points.len()
    } else {
        run.points.len().saturating_sub(1)
    };
    // Each step, and whether a break comes before it.
    let mut leaves: Vec<(Leaf, bool)> = Vec::new();
    let mut floor_before: Option<f64> = None;
    // Which straight stretch each step is of: a segment in line with the
    // one before, the same way, is of its stretch, so the points of a
    // straight run of the curve are merged as one.
    let mut stretch = 0_usize;
    let mut heading: Option<(f64, f64)> = None;
    for index in 0..count {
        let (Some(&a), Some(&b)) = (
            run.points.get(index),
            run.points.get((index + 1) % run.points.len()),
        ) else {
            continue;
        };
        let length_mm = a.distance_to(b);
        if length_mm <= 1e-12 {
            continue;
        }
        let along = ((b.x - a.x) / length_mm, (b.y - a.y) / length_mm);
        let in_line = heading.is_some_and(|(hx, hy)| {
            (hx * along.1 - hy * along.0).abs() <= IN_LINE && hx * along.0 + hy * along.1 > 0.0
        });
        if !in_line {
            stretch += 1;
        }
        heading = Some(along);
        let steps = (length_mm / FOLLOW_STEP_MM).ceil().max(1.0);
        let mut from = a;
        let mut step = 1.0;
        while step <= steps {
            let to = if step < steps {
                Point::new(
                    a.x + (b.x - a.x) * step / steps,
                    a.y + (b.y - a.y) * step / steps,
                )
            } else {
                b
            };
            step += 1.0;
            let mut z_mm = cut.probe.lifted_over_mm(from, to)?;
            if other_floor && z_mm.is_some_and(|z| z - leave_mm <= floor_mm + UNMACHINABLE_MM) {
                // Standing on a floor that is not the models' own: no
                // surface here to cut.
                z_mm = None;
            }
            let floor_here = surface.floor_step_at(from);
            let broken = floor_before.is_some_and(|f| (f - floor_here).abs() > FLOOR_CHANGE_MM);
            floor_before = Some(floor_here);
            leaves.push((
                Leaf {
                    a: from,
                    b: to,
                    z_mm,
                    stretch,
                },
                broken,
            ));
            from = to;
        }
    }
    if leaves.is_empty() {
        return Ok(Vec::new());
    }
    let gap = |(leaf, broken): &(Leaf, bool)| leaf.z_mm.is_none() || *broken;
    // A closed curve with a break is cut from after its first break, so
    // its end runs on into its beginning.
    let mut closed = run.closed;
    if closed && let Some(at) = leaves.iter().position(gap) {
        leaves.rotate_left(at);
        closed = false;
    }
    let mut out = Vec::new();
    let mut group: Vec<Leaf> = Vec::new();
    let flush = |group: &mut Vec<Leaf>, out: &mut Vec<(Vec<Point3>, bool)>| {
        if !group.is_empty() {
            let mut points = leaf_points(surface, group, closed);
            if closed {
                points.pop();
            }
            if points.len() >= 2 {
                out.push((points, closed));
            }
        }
        group.clear();
    };
    for item in &leaves {
        if gap(item) {
            flush(&mut group, &mut out);
        }
        if item.0.z_mm.is_some() {
            group.push(item.0);
        }
    }
    flush(&mut group, &mut out);
    Ok(out)
}

/// `points`, a curve in plan, with the points that lie within
/// `tolerance_mm` of the chord between the points kept either side left
/// out (Douglas–Peucker). The first point is kept, and an open curve's
/// last; a closed curve, whose last point is joined to its first, keeps
/// at least three. Deterministic: the farthest point of a stretch, the
/// first of equals, splits it.
pub(super) fn simplified(points: &[Point], closed: bool, tolerance_mm: f64) -> Vec<Point> {
    let mut path: Vec<Point> = points.to_vec();
    if closed && let Some(&first) = points.first() {
        path.push(first);
    }
    if path.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; path.len()];
    let last = path.len() - 1;
    if let Some(first) = keep.first_mut() {
        *first = true;
    }
    if let Some(b) = keep.get_mut(last) {
        *b = true;
    }
    let mut stack = vec![(0_usize, last)];
    while let Some((from, to)) = stack.pop() {
        let (Some(&a), Some(&b)) = (path.get(from), path.get(to)) else {
            continue;
        };
        let mut farthest: Option<(f64, usize)> = None;
        for (k, &p) in path.iter().enumerate().take(to).skip(from + 1) {
            let d = distance_to_chord(a, b, p);
            if farthest.is_none_or(|(most, _)| d > most) {
                farthest = Some((d, k));
            }
        }
        if let Some((d, k)) = farthest
            && d > tolerance_mm
        {
            if let Some(kept) = keep.get_mut(k) {
                *kept = true;
            }
            stack.push((k, to));
            stack.push((from, k));
        }
    }
    let mut out: Vec<Point> = path
        .iter()
        .zip(&keep)
        .filter(|(_, kept)| **kept)
        .map(|(p, _)| *p)
        .collect();
    if closed {
        out.pop();
        if out.len() < 3 {
            return points.to_vec();
        }
    }
    out
}

/// How far `p` is from the straight stretch from `a` to `b`, mm.
fn distance_to_chord(a: Point, b: Point, p: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - a.x - dx * t).hypot(p.y - a.y - dy * t)
}

#[cfg(test)]
mod tests;
