// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A carve on the model's surface
//! (`docs/specs/phase-7/both-ways-and-carved-inlay.md`, capabilities
//! 205–208 and S35; design addendum, "The carved surface `C`", "The map
//! Σ" and "S35 on the written program").
//!
//! A carve on a surface is the flat carve re-heighted point by point.
//! The flat V-Carve machinery runs as it always does, from the flat start
//! plane; [`reheight`] then takes every move through the map Σ, which
//! keeps its place in plan and replaces its Z so that its depths are
//! measured from the **carved surface** `C` ([`CarvedSurface`]): the
//! named models' surface as the last Surface Finish before the carve cut
//! it, raised by that finish's stock to leave.
//!
//! - A V-bit point at flat depth `d` goes to `H(p, w(d)) − d`, with `w`
//!   the bit's half width at `d` and `H(p, r)` the highest `C` within
//!   `r` of `p` ([`Follow::Wall`]). On a level surface that is the flat
//!   Z itself, so the carve is the flat carve move for move. While the
//!   surface is less steep than the bit's flank (the slope rule,
//!   [`CarvedSurface::steepest`]), the flank is above `C` everywhere
//!   outside the circle it cuts, so the cut's edge is on or inside the
//!   drawn outline (S35).
//! - A clearing pass at flat depth `d` is its cutter dropped onto
//!   `C − d` ([`Follow::Drop`]): no part of it is below that surface,
//!   and the flat machinery keeps it inside the floor's footprint.
//!
//! [`check_in_design`] is S35 on a toolpath: the true tool shape swept
//! along every cutting move against `C`, outside the design and over
//! its floor. The generators run it on what they make; the export
//! safety pass makes the same surface from the project and runs it on
//! the written program.

pub mod flush;
pub mod male;
#[cfg(test)]
mod tests;

use dc_geometry::profile::BitProfile;
use dc_geometry::{EPS_MM, HeightGrid, Point, Point3, Rect, Region};
use dc_project::{Face, InstanceId, Operation, OperationId, Project};

use crate::context::{rates_of, tool_of};
use crate::error::CamError;
use crate::run::{RunLabel, ToolRun};
use crate::surface::{FINE_CELL_MM, Surface, Tip, descent_feed_mm_min, drop_tip_mm};
use crate::toolpath::{Move, MoveKind, Toolpath};
use crate::warning::Warning;

/// The longest straight step, in plan, a re-heighted move is cut into,
/// mm: about two cells of the carved surface.
pub const CARVE_STEP_MM: f64 = 0.1;

/// How far the straight line between two re-heighted points may pass
/// below the map's height half way along before the step is halved,
/// mm (the S35 slack).
pub const CARVE_SAG_MM: f64 = 0.005;

/// The shortest step a re-heighted move is halved to, mm.
pub const CARVE_MIN_STEP_MM: f64 = 0.01;

/// What the slope rule keeps the surface under the bit's flank by,
/// degrees (capability 206: `90° − α/2 − 5°`).
pub const SLOPE_MARGIN_DEG: f64 = 5.0;

/// Steeper than this, and within the limit, the carve warns
/// `inlay_surface_steep`: the glue gap across the slope is under
/// `cos 45° ≈ 0.71` of its height (capability 206).
pub const STEEP_WARN_DEG: f64 = 45.0;

/// How far past the male's band S35 lets its runs cut, mm: its edge pass
/// cuts the band's edge upright, and only the plug is kept (S35).
const MALE_ROOM_MM: f64 = 5.0;

/// How far below the carved surface a cutting point may go outside the
/// design, or below the floor inside it, mm (S35).
pub const IN_DESIGN_TOLERANCE_MM: f64 = 0.01;

/// The carved surface `C` over a carve's area (capability 205): one
/// height grid in cells of [`FINE_CELL_MM`], the finish's surface as it
/// cut it (the higher of the models and the floor, never above the stock
/// top), raised by the finish's stock to leave.
#[derive(Debug, Clone)]
pub struct CarvedSurface {
    grid: HeightGrid,
    leave_mm: f64,
    finish: OperationId,
    top_z_mm: f64,
}

impl CarvedSurface {
    /// The carved surface of carve `op`, which names `models`, under
    /// `design` (its regions in project space): over the design grown by
    /// `grid_mm`, everything any of the carve's tools reaches, and
    /// checked over the design grown by `cut_mm`, the widest cut.
    ///
    /// # Errors
    ///
    /// - [`CamError::InlaySurfaceNotCarved`]: no enabled Surface Finish
    ///   before `op`, on its face, names every model, or the one that
    ///   does does not reach every point of the design grown by `cut_mm`
    ///   (capability 208);
    /// - [`CamError::InlaySurfaceOffModel`]: a point of the design grown
    ///   by `cut_mm` is not over the models (capability 214);
    /// - what [`Surface::of_finish`] refuses, and a grid that cannot be
    ///   made ([`CamError::Geometry`]).
    pub fn of_carve(
        project: &Project,
        op: &OperationId,
        models: &[InstanceId],
        design: &[Region],
        cut_mm: f64,
        grid_mm: f64,
    ) -> Result<Self, CamError> {
        let finish = finish_of(project, op, models)?;
        let surface = Surface::of_finish(project, finish)?;
        let grown = offset_regions(design, cut_mm)?;
        let finish_reach_mm = surface.tip().radius_mm();
        for p in vertices(&grown) {
            if !surface.outline().iter().any(|r| r.contains_point(p)) {
                return Err(CamError::InlaySurfaceOffModel {
                    op: op.clone(),
                    x_mm: p.x,
                    y_mm: p.y,
                });
            }
            if !surface.domain_holds(p, finish_reach_mm) {
                return Err(CamError::InlaySurfaceNotCarved {
                    op: op.clone(),
                    finish: Some(finish.id.clone()),
                });
            }
        }
        let reached = offset_regions(design, grid_mm.max(cut_mm))?;
        let Some(bounds) = bounds_of(&reached) else {
            return Err(CamError::internal("a carve on a surface has no design"));
        };
        let margin_mm = 2.0 * FINE_CELL_MM;
        let area = Rect {
            min: Point::new(bounds.min.x - margin_mm, bounds.min.y - margin_mm),
            max: Point::new(bounds.max.x + margin_mm, bounds.max.y + margin_mm),
        };
        Self::over(&surface, finish, area)
    }

    /// The carved surface `surface`, the Surface of `finish`, makes over
    /// `area`, on the lattice ([`on_lattice`]).
    pub(crate) fn over(
        surface: &Surface,
        finish: &dc_project::SurfaceFinishOp,
        area: Rect,
    ) -> Result<Self, CamError> {
        let grid = surface.heights_over(on_lattice(area), FINE_CELL_MM)?;
        Ok(Self {
            grid,
            leave_mm: finish.leave_mm,
            finish: finish.id.clone(),
            top_z_mm: surface.stock_top_z_mm(),
        })
    }

    /// The Surface Finish whose cut this surface is.
    #[must_use]
    pub fn finish(&self) -> &OperationId {
        &self.finish
    }

    /// The stock top, mm: the flat carve's start plane.
    #[must_use]
    pub fn top_z_mm(&self) -> f64 {
        self.top_z_mm
    }

    /// The heights, without the stock to leave.
    #[must_use]
    pub fn grid(&self) -> &HeightGrid {
        &self.grid
    }

    /// The finish's stock to leave, mm, which every height here adds.
    #[must_use]
    pub fn leave_mm(&self) -> f64 {
        self.leave_mm
    }

    /// `C(p)`, mm: the carved surface over the cell at `p`; `None` off
    /// the grid.
    #[must_use]
    pub fn at_mm(&self, p: Point) -> Option<f64> {
        self.grid.top_at(p).map(|z| z + self.leave_mm)
    }

    /// `H(p, r)`, mm: the highest the carved surface is over any cell
    /// within `r_mm` of `p` (its nearest point).
    #[must_use]
    pub fn highest_within_mm(&self, p: Point, r_mm: f64) -> Option<f64> {
        drop_tip_mm(&self.grid, &Tip::flat(r_mm.max(0.0)), p).map(|z| z + self.leave_mm)
    }

    /// The highest tip height at `p` at which no part of `tip` is below
    /// the carved surface, mm.
    #[must_use]
    pub fn drop_mm(&self, tip: &Tip, p: Point) -> Option<f64> {
        drop_tip_mm(&self.grid, tip, p).map(|z| z + self.leave_mm)
    }

    /// The steepest slope of the carved surface over `regions`, degrees,
    /// and where: in each cell whose middle is in one of them, the
    /// steeper of its two central differences. `None` with no such cell.
    #[must_use]
    pub fn steepest(&self, regions: &[Region]) -> Option<(Point, f64)> {
        let c = self.grid.cell_mm();
        let (nx, ny) = (self.grid.nx(), self.grid.ny());
        let mut steepest: Option<(Point, f64)> = None;
        for j in 1..ny.saturating_sub(1) {
            for i in 1..nx.saturating_sub(1) {
                let z = |i: u32, j: u32| self.grid.z_mm(i, j);
                let (Some(e), Some(w), Some(n), Some(s)) =
                    (z(i + 1, j), z(i - 1, j), z(i, j + 1), z(i, j - 1))
                else {
                    continue;
                };
                let rise = ((e - w).abs()).max((n - s).abs()) / (2.0 * c);
                let slope_deg = rise.atan().to_degrees();
                if steepest.is_some_and(|(_, s)| s >= slope_deg) {
                    continue;
                }
                let cell = self.grid.cell_rect(i, j);
                let middle = Point::new(
                    (cell.min.x + cell.max.x) / 2.0,
                    (cell.min.y + cell.max.y) / 2.0,
                );
                if regions.iter().any(|r| r.contains_point(middle)) {
                    steepest = Some((middle, slope_deg));
                }
            }
        }
        steepest
    }

    /// The slope rule (capability 206) for a carve `op` with `profile`
    /// over `regions` (the design grown by the widest cut): the error
    /// past `90° − β − 5°` (`β` the flank's angle from the axis), the
    /// warning over [`STEEP_WARN_DEG`], nothing otherwise.
    ///
    /// # Errors
    ///
    /// [`CamError::InlaySurfaceTooSteep`].
    pub fn check_slope(
        &self,
        op: &OperationId,
        profile: &BitProfile,
        regions: &[Region],
    ) -> Result<Option<Warning>, CamError> {
        let Some((at, slope_deg)) = self.steepest(regions) else {
            return Ok(None);
        };
        let limit_deg = slope_limit_deg(profile);
        if slope_deg > limit_deg {
            return Err(CamError::InlaySurfaceTooSteep {
                op: op.clone(),
                x_mm: at.x,
                y_mm: at.y,
                slope_deg,
                limit_deg,
            });
        }
        Ok(
            (slope_deg > STEEP_WARN_DEG).then(|| Warning::InlaySurfaceSteep {
                op: op.clone(),
                x_mm: at.x,
                y_mm: at.y,
                slope_deg,
            }),
        )
    }
}

/// `90° − β − 5°`, degrees: the steepest surface a carve with
/// `profile` may follow, `β` the angle of its flank from its axis (a
/// V-bit's half angle, a tapered ball nose's taper).
#[must_use]
pub fn slope_limit_deg(profile: &BitProfile) -> f64 {
    90.0 - profile.slope().atan().to_degrees() - SLOPE_MARGIN_DEG
}

/// `area` grown to the lattice of [`FINE_CELL_MM`] from the origin: its
/// corners on multiples of the cell, so every carved surface's cells
/// are the same cells, and the male's mirror and move
/// ([`dc_project::surface_male`]) put them on the lattice again.
fn on_lattice(area: Rect) -> Rect {
    let c = FINE_CELL_MM;
    Rect {
        min: Point::new((area.min.x / c).floor() * c, (area.min.y / c).floor() * c),
        max: Point::new((area.max.x / c).ceil() * c, (area.max.y / c).ceil() * c),
    }
}

/// The last enabled Surface Finish before `op`, on its face, whose
/// targets include every one of `models`.
pub(crate) fn finish_of<'p>(
    project: &'p Project,
    op: &OperationId,
    models: &[InstanceId],
) -> Result<&'p dc_project::SurfaceFinishOp, CamError> {
    let index = project
        .operations
        .iter()
        .position(|o| o.id() == op)
        .ok_or_else(|| CamError::UnknownOperation { op: op.clone() })?;
    let face = project
        .operations
        .get(index)
        .map_or(Face::Top, Operation::face);
    project
        .operations
        .iter()
        .take(index)
        .rev()
        .find_map(|o| match o {
            Operation::SurfaceFinish(f)
                if f.enabled && f.face == face && models.iter().all(|m| f.targets.contains(m)) =>
            {
                Some(f)
            }
            _ => None,
        })
        .ok_or_else(|| CamError::InlaySurfaceNotCarved {
            op: op.clone(),
            finish: None,
        })
}

/// `regions` grown by `distance_mm` (shrunk, below 0): each outer
/// offset out and each hole in, nested again.
fn offset_regions(regions: &[Region], distance_mm: f64) -> Result<Vec<Region>, CamError> {
    crate::vcarve::grown(regions, distance_mm)
}

/// Every vertex of `regions`' loops.
fn vertices(regions: &[Region]) -> Vec<Point> {
    regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .flat_map(|c| c.polyline().vertices().iter().map(|v| v.point()))
        .collect()
}

/// The box round `regions`' outer loops.
fn bounds_of(regions: &[Region]) -> Option<Rect> {
    regions
        .iter()
        .filter_map(|r| r.outer().polyline().bounds())
        .reduce(|all, b| all.including(b.min).including(b.max))
}

/// How a run follows the carved surface.
#[derive(Debug, Clone, Copy)]
pub enum Follow {
    /// A V-bit or tapered ball nose cutting walls: a point at flat depth
    /// `d` goes to `H(p, w(d)) − d`.
    Wall {
        /// The bit's profile, for `w(d)`.
        profile: BitProfile,
    },
    /// A clearing pass: its cutter dropped onto `C − d`.
    Drop {
        /// The cutter.
        tip: Tip,
    },
}

/// The map Σ of one run (design addendum, "The map Σ").
#[derive(Debug, Clone, Copy)]
pub struct Sigma<'a> {
    /// The surface the depths are measured from.
    pub carved: &'a CarvedSurface,
    /// How the run's tool follows it.
    pub follow: Follow,
    /// The flat carve's start plane, mm: depths are measured down from
    /// it.
    pub start_plane_z_mm: f64,
    /// How far below the carved surface the carve's start surface is,
    /// mm: 0 on the female; on the male `D − G` below its face.
    pub below_mm: f64,
}

impl Sigma<'_> {
    /// Where the flat point `(p, z_mm)` goes, mm; `None` off the grid.
    /// A point at or above the stock top keeps its Z.
    #[must_use]
    pub fn z_at(&self, p: Point, z_mm: f64) -> Option<f64> {
        if z_mm >= self.carved.top_z_mm - EPS_MM {
            return Some(z_mm);
        }
        // Above the start plane (the male's surround between its face
        // and its walls' start, `D − G` of it) `d` is below 0: the point
        // stays that far under the surface it measures from, as the flat
        // carve's stays under the board's top.
        let d = self.start_plane_z_mm - z_mm;
        let surface_mm = match self.follow {
            Follow::Wall { profile } => self
                .carved
                .highest_within_mm(p, profile.half_width_mm(d.max(0.0)))?,
            Follow::Drop { tip } => self.carved.drop_mm(&tip, p)?,
        };
        Some(surface_mm - self.below_mm - d)
    }
}

/// `toolpath`, cut flat from the start plane, re-heighted by `sigma`
/// (design addendum, "Moves"): a rapid straight down keeps its column
/// and goes to its mapped height, above what an earlier pass cut there;
/// one that moves across and down below the stock top stops at the top
/// and the rest is a plunge; a straight cut is cut into steps of
/// at most [`CARVE_STEP_MM`] in plan, halved where the line would sag
/// below the map by more than [`CARVE_SAG_MM`], each fed as it was but
/// slowed on a descent to `plunge_mm_min` (S10, S26); an arc stays an
/// arc where the map leaves every point of it where it was, and is cut
/// as straight steps otherwise. A move whose every point the map leaves
/// where it was is kept as it is, so on a level surface the toolpath is
/// returned unchanged.
///
/// # Errors
///
/// [`CamError::Internal`] for a point off the carved surface's grid,
/// which [`CarvedSurface::of_carve`] made to cover the carve.
pub fn reheight(
    toolpath: &Toolpath,
    sigma: &Sigma<'_>,
    plunge_mm_min: f64,
    tolerance_mm: f64,
) -> Result<Toolpath, CamError> {
    let top_mm = sigma.carved.top_z_mm;
    let off_grid = || CamError::internal("a carve on a surface left its surface's grid");
    let mut out: Vec<Move> = Vec::with_capacity(toolpath.moves.len());
    // Where the flat toolpath is, and where the re-heighted one is.
    let mut flat: Option<Point3> = None;
    let mut cut: Option<Point3> = None;
    for mv in &toolpath.moves {
        let Some(from) = flat else {
            flat = Some(mv.to);
            let to = Point3::new(
                mv.to.x,
                mv.to.y,
                sigma.z_at(mv.to.xy(), mv.to.z).ok_or_else(off_grid)?,
            );
            out.push(Move { to, ..*mv });
            cut = Some(to);
            continue;
        };
        flat = Some(mv.to);
        let at = cut.unwrap_or(from);
        match mv.kind {
            MoveKind::Dwell { .. } => out.push(Move { to: at, ..*mv }),
            MoveKind::Rapid => {
                let z = sigma.z_at(mv.to.xy(), mv.to.z).ok_or_else(off_grid)?;
                let to = Point3::new(mv.to.x, mv.to.y, z);
                let down = z < at.z - EPS_MM;
                // Where the map leaves it, as the flat carve has it: a
                // level surface's carve is the flat carve. Anywhere else a
                // rapid down below the stock top stops at the top and the
                // rest is fed at the plunge rate: the earlier pass the flat
                // rapid stopped above is re-heighted at its own points, and
                // what it left need not stand under this one's column at
                // the height the flat rapid assumed.
                let unmoved = (z - mv.to.z).abs() <= EPS_MM;
                if !down || z >= top_mm - EPS_MM || unmoved {
                    out.push(Move::rapid(to));
                } else {
                    // Down below the stock top: rapid to it, then plunge.
                    if at.z > top_mm + EPS_MM {
                        out.push(Move::rapid(Point3::new(mv.to.x, mv.to.y, top_mm)));
                    }
                    out.push(Move::linear(to, plunge_mm_min));
                }
                cut = Some(to);
            }
            MoveKind::Linear | MoveKind::ArcCw { .. } | MoveKind::ArcCcw { .. } => {
                let feed_mm_min = mv
                    .feed_mm_min
                    .ok_or_else(|| CamError::internal("a carve's cutting move has no feed"))?;
                let along = flattened(from, mv, tolerance_mm);
                let mut mapped = Vec::with_capacity(along.len());
                let mut moved = false;
                for p in &along {
                    let z = sigma.z_at(p.xy(), p.z).ok_or_else(off_grid)?;
                    moved |= (z - p.z).abs() > EPS_MM;
                    mapped.push(Point3::new(p.x, p.y, z));
                }
                if !moved {
                    out.push(*mv);
                    cut = Some(mv.to);
                    continue;
                }
                let mut a = at;
                let mut a_flat = from;
                for (b_flat, b) in along.iter().zip(&mapped) {
                    for (q, _) in refined(sigma, a_flat, a, *b_flat, *b, 0)? {
                        out.push(Move::linear(
                            q,
                            descent_feed_mm_min(a, q, feed_mm_min, plunge_mm_min),
                        ));
                        a = q;
                    }
                    a_flat = *b_flat;
                }
                cut = Some(a);
            }
        }
    }
    Ok(Toolpath { moves: out })
}

/// The points a cutting move `mv` from `from` passes, flat, at most
/// [`CARVE_STEP_MM`] apart in plan, its end last: an arc flattened to
/// `tolerance_mm` first.
fn flattened(from: Point3, mv: &Move, tolerance_mm: f64) -> Vec<Point3> {
    let corners: Vec<Point3> = match mv.kind {
        MoveKind::ArcCw { centre } | MoveKind::ArcCcw { centre } => {
            let r = from.xy().distance_to(centre);
            let a0 = (from.y - centre.y).atan2(from.x - centre.x);
            let a1 = (mv.to.y - centre.y).atan2(mv.to.x - centre.x);
            let ccw = matches!(mv.kind, MoveKind::ArcCcw { .. });
            let turn = if ccw { a1 - a0 } else { a0 - a1 };
            let mut sweep = turn.rem_euclid(std::f64::consts::TAU);
            if sweep <= 1e-9 {
                sweep = std::f64::consts::TAU;
            }
            let step = if r > tolerance_mm {
                2.0 * (1.0 - tolerance_mm / r).acos()
            } else {
                sweep
            };
            let n = pieces(sweep / step.max(1e-3));
            (1..=n)
                .map(|k| {
                    let t = f64::from(k) / f64::from(n);
                    if k == n {
                        return mv.to;
                    }
                    let a = if ccw { a0 + sweep * t } else { a0 - sweep * t };
                    Point3::new(
                        centre.x + r * a.cos(),
                        centre.y + r * a.sin(),
                        from.z + (mv.to.z - from.z) * t,
                    )
                })
                .collect()
        }
        _ => vec![mv.to],
    };
    let mut out = Vec::new();
    let mut a = from;
    for b in corners {
        let n = pieces(a.xy().distance_to(b.xy()) / CARVE_STEP_MM);
        for k in 1..=n {
            let t = f64::from(k) / f64::from(n);
            out.push(if k == n {
                b
            } else {
                Point3::new(
                    a.x + (b.x - a.x) * t,
                    a.y + (b.y - a.y) * t,
                    a.z + (b.z - a.z) * t,
                )
            });
        }
        a = b;
    }
    out
}

/// How many pieces `ratio` rounds up to, at least 1, at most a million.
fn pieces(ratio: f64) -> u32 {
    if ratio.is_finite() && ratio > 1.0 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "held to 1..=1e6 by the test and the min"
        )]
        let n = ratio.ceil().min(1.0e6) as u32;
        n
    } else {
        1
    }
}

/// The step from `a` (flat `a_flat`) to `b` (flat `b_flat`), halved
/// while the map's height half way is above the straight line by more
/// than [`CARVE_SAG_MM`] and the step is longer than
/// [`CARVE_MIN_STEP_MM`]: the points to cut to, `b` last.
fn refined(
    sigma: &Sigma<'_>,
    a_flat: Point3,
    a: Point3,
    b_flat: Point3,
    b: Point3,
    depth: u32,
) -> Result<Vec<(Point3, Point3)>, CamError> {
    let mid_flat = Point3::new(
        (a_flat.x + b_flat.x) / 2.0,
        (a_flat.y + b_flat.y) / 2.0,
        (a_flat.z + b_flat.z) / 2.0,
    );
    let z = sigma
        .z_at(mid_flat.xy(), mid_flat.z)
        .ok_or_else(|| CamError::internal("a carve on a surface left its surface's grid"))?;
    let line_z = (a.z + b.z) / 2.0;
    let long = a.xy().distance_to(b.xy()) > CARVE_MIN_STEP_MM;
    if z > line_z + CARVE_SAG_MM && long && depth < 16 {
        let mid = Point3::new(mid_flat.x, mid_flat.y, z);
        let mut out = refined(sigma, a_flat, a, mid_flat, mid, depth + 1)?;
        out.extend(refined(sigma, mid_flat, mid, b_flat, b, depth + 1)?);
        return Ok(out);
    }
    Ok(vec![(b, b_flat)])
}

/// Where a run's tool may not go below the carved surface (S35): outside
/// `design` by more than [`IN_DESIGN_TOLERANCE_MM`], and inside it below
/// the floor `C − below − floor_mm`.
#[derive(Debug, Clone, Copy)]
pub struct InDesign<'a> {
    /// The surface.
    pub carved: &'a CarvedSurface,
    /// The design's regions: outside them the tool stays above `C`.
    pub design: &'a [Region],
    /// How far below the carved surface the start surface is, mm (0 on
    /// the female).
    pub below_mm: f64,
    /// How far below the start surface the floor is, mm.
    pub floor_mm: f64,
}

/// Where and how far a cutting point is below what it may cut (S35).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutOfDesign {
    /// The tool's tip, mm.
    pub at: Point3,
    /// How far below, mm.
    pub below_mm: f64,
}

/// S35 on `toolpath` cut with `tip`: every cutting move, sampled every
/// [`CARVE_MIN_STEP_MM`]·5 in plan and at its ends, puts no part of the
/// tool below the carved surface over a cell outside the design (the
/// design grown by half a cell's diagonal) by more than
/// [`IN_DESIGN_TOLERANCE_MM`], nor below the floor over any cell. The
/// first point that does is returned.
///
/// # Errors
///
/// [`CamError::Geometry`] when the design cannot be grown.
pub fn check_in_design(
    toolpath: &Toolpath,
    tip: &Tip,
    rule: &InDesign<'_>,
    tolerance_mm: f64,
) -> Result<Option<OutOfDesign>, CamError> {
    Ok(Limits::of(rule)?.check(toolpath, tip, rule.carved.grid(), tolerance_mm))
}

/// How far a flattened outline may stand from its arcs when
/// [`cells_inside`] sorts the cells by it, mm.
const INSIDE_FLATTEN_MM: f64 = 1e-3;

/// Whether the middle of each of `grid`'s cells (row by row, `j · nx +
/// i`) is inside one of `regions`, exactly as [`Region::contains_point`]
/// says, without asking it of every cell: each row is filled between
/// the crossings of the outlines flattened within 1 µm (`INSIDE_FLATTEN_MM`)
/// (even-odd, region by region), and only the cells whose middle lies
/// within twice that of a flattened edge, where the flattening could
/// sort them otherwise, are asked of the regions themselves.
#[must_use]
pub fn cells_inside(grid: &HeightGrid, regions: &[Region]) -> Vec<bool> {
    let (nx, ny) = (grid.nx() as usize, grid.ny() as usize);
    let mut inside = vec![false; nx * ny];
    if nx == 0 || ny == 0 {
        return inside;
    }
    let c = grid.cell_mm();
    let origin = grid.origin();
    let middle = |i: usize, j: usize| {
        #[allow(clippy::cast_possible_truncation, reason = "a grid's index fits u32")]
        let cell = grid.cell_rect(i as u32, j as u32);
        Point::new(
            (cell.min.x + cell.max.x) / 2.0,
            (cell.min.y + cell.max.y) / 2.0,
        )
    };
    let band_mm = 2.0 * INSIDE_FLATTEN_MM;
    let mut doubtful = vec![false; nx * ny];
    // The index range of cells whose middle may lie within `lo..=hi`
    // along one axis, middles at `start + (k + ½)·c`.
    let span = |lo: f64, hi: f64, start: f64, n: usize| -> Option<(usize, usize)> {
        let first = ((lo - start) / c - 0.5).floor().max(0.0);
        let last = ((hi - start) / c - 0.5).ceil();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "held within the grid by the comparisons"
        )]
        {
            if last < 0.0 || first > (n - 1) as f64 {
                return None;
            }
            Some((first as usize, (last as usize).min(n - 1)))
        }
    };
    for region in regions {
        let rings: Vec<Vec<Point>> = std::iter::once(region.outer())
            .chain(region.holes())
            .map(|contour| {
                contour
                    .polyline()
                    .with_arcs_flattened(INSIDE_FLATTEN_MM)
                    .vertices()
                    .iter()
                    .map(|v| v.point())
                    .collect()
            })
            .collect();
        let edges = || {
            rings.iter().flat_map(|ring| {
                (0..ring.len())
                    .filter_map(move |k| Some((*ring.get(k)?, *ring.get((k + 1) % ring.len())?)))
            })
        };
        for (j, row) in inside.chunks_mut(nx).enumerate() {
            let y = middle(0, j).y;
            let mut crossings: Vec<f64> = edges()
                .filter(|(a, b)| (a.y > y) != (b.y > y))
                .map(|(a, b)| a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x))
                .collect();
            crossings.sort_by(f64::total_cmp);
            for &[from, to] in crossings.as_chunks::<2>().0 {
                let Some((i0, i1)) = span(from, to, origin.x, nx) else {
                    continue;
                };
                for (i, cell) in row.iter_mut().enumerate().take(i1 + 1).skip(i0) {
                    let x = middle(i, j).x;
                    if x > from && x < to {
                        *cell = true;
                    }
                }
            }
        }
        for (a, b) in edges() {
            let (Some((i0, i1)), Some((j0, j1))) = (
                span(a.x.min(b.x) - band_mm, a.x.max(b.x) + band_mm, origin.x, nx),
                span(a.y.min(b.y) - band_mm, a.y.max(b.y) + band_mm, origin.y, ny),
            ) else {
                continue;
            };
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let p = middle(i, j);
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let l2 = dx * dx + dy * dy;
                    let t = if l2 > 0.0 {
                        (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    if p.distance_to(Point::new(a.x + dx * t, a.y + dy * t)) <= band_mm
                        && let Some(slot) = doubtful.get_mut(j * nx + i)
                    {
                        *slot = true;
                    }
                }
            }
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let k = j * nx + i;
            if doubtful.get(k).copied().unwrap_or(false)
                && let Some(slot) = inside.get_mut(k)
            {
                let p = middle(i, j);
                *slot = regions.iter().any(|r| r.contains_point(p));
            }
        }
    }
    inside
}

/// S35's limits over a carved surface's cells, worked out once
/// ([`Limits::of`]) and asked of any number of moves
/// ([`Limits::check`]): the export safety pass holds every block of a
/// run to one.
#[derive(Debug, Clone)]
pub struct Limits {
    /// Each cell: the height it may not be cut below, mm; NaN where the
    /// grid has none.
    least: Vec<f64>,
    /// The highest of them, mm.
    highest: f64,
}

impl Limits {
    /// The limits of `rule`: over a cell whose middle is outside the
    /// design grown by half a cell's diagonal, the carved surface (less
    /// `below_mm`); over any other, its floor.
    ///
    /// # Errors
    ///
    /// [`CamError::Geometry`] when the design cannot be grown.
    pub fn of(rule: &InDesign<'_>) -> Result<Self, CamError> {
        let grid = rule.carved.grid();
        let c = grid.cell_mm();
        let grown = offset_regions(rule.design, c * std::f64::consts::FRAC_1_SQRT_2)?;
        let inside = cells_inside(grid, &grown);
        let (nx, ny) = (grid.nx(), grid.ny());
        let mut least = vec![f64::NAN; nx as usize * ny as usize];
        let mut highest = f64::NEG_INFINITY;
        for j in 0..ny {
            for i in 0..nx {
                let Some(z) = grid.z_mm(i, j) else { continue };
                let z = z + rule.carved.leave_mm();
                let outside = !inside
                    .get(j as usize * nx as usize + i as usize)
                    .copied()
                    .unwrap_or(false);
                let limit = if outside {
                    z - rule.below_mm
                } else {
                    z - rule.below_mm - rule.floor_mm
                };
                if let Some(slot) = least.get_mut(j as usize * nx as usize + i as usize) {
                    *slot = limit;
                }
                highest = highest.max(limit);
            }
        }
        Ok(Self { least, highest })
    }

    /// The first point of `toolpath`'s cutting moves, cut with `tip`,
    /// that puts the tool below these limits over `grid`'s cells by more
    /// than [`IN_DESIGN_TOLERANCE_MM`] and `tolerance_mm`; `None` when
    /// none does ([`check_in_design`]).
    #[must_use]
    pub fn check(
        &self,
        toolpath: &Toolpath,
        tip: &Tip,
        grid: &HeightGrid,
        tolerance_mm: f64,
    ) -> Option<OutOfDesign> {
        let nx = grid.nx();
        let step_mm = 5.0 * CARVE_MIN_STEP_MM;
        let radius_mm = tip.radius_mm();
        let mut from: Option<Point3> = None;
        for mv in &toolpath.moves {
            let start = from.replace(mv.to);
            if !mv.is_cut() {
                continue;
            }
            let Some(start) = start else { continue };
            let samples = flattened(start, mv, tolerance_mm);
            let mut a = start;
            let mut points = vec![start];
            for b in samples {
                let n = pieces(a.xy().distance_to(b.xy()) / step_mm);
                for k in 1..=n {
                    let t = f64::from(k) / f64::from(n);
                    points.push(Point3::new(
                        a.x + (b.x - a.x) * t,
                        a.y + (b.y - a.y) * t,
                        a.z + (b.z - a.z) * t,
                    ));
                }
                a = b;
            }
            for p in points {
                if p.z >= self.highest {
                    continue;
                }
                // Only as far out as the tool is below the highest limit.
                let reach_mm = reach_below(tip, self.highest - p.z).min(radius_mm);
                let (i0, j0) = cell_index(grid, Point::new(p.x - reach_mm, p.y - reach_mm));
                let (i1, j1) = cell_index(grid, Point::new(p.x + reach_mm, p.y + reach_mm));
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        let Some(limit) = self
                            .least
                            .get(j as usize * nx as usize + i as usize)
                            .copied()
                            .filter(|l| !l.is_nan())
                        else {
                            continue;
                        };
                        let cell = grid.cell_rect(i, j);
                        let near = Point::new(
                            p.x.clamp(cell.min.x, cell.max.x),
                            p.y.clamp(cell.min.y, cell.max.y),
                        );
                        let Some(h) = tip.height_mm(p.xy().distance_to(near)) else {
                            continue;
                        };
                        let below_mm = limit - (p.z + h);
                        if below_mm > IN_DESIGN_TOLERANCE_MM + tolerance_mm {
                            return Some(OutOfDesign { at: p, below_mm });
                        }
                    }
                }
            }
        }
        None
    }
}

/// The cell of `grid` nearest `p`, clamped to the grid.
fn cell_index(grid: &HeightGrid, p: Point) -> (u32, u32) {
    let c = grid.cell_mm();
    let origin = grid.origin();
    let index = |v: f64, n: u32| -> u32 {
        let last = f64::from(n.saturating_sub(1));
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 0..=n-1 first"
        )]
        let i = v.floor().clamp(0.0, last) as u32;
        i
    };
    (
        index((p.x - origin.x) / c, grid.nx()),
        index((p.y - origin.y) / c, grid.ny()),
    )
}

/// How far from its axis `tip` is still less than `rise_mm` above its
/// tip, mm: beyond it no cell can be above the tool.
fn reach_below(tip: &Tip, rise_mm: f64) -> f64 {
    let radius_mm = tip.radius_mm();
    // The height grows with the distance: halve to where it passes.
    let (mut lo, mut hi) = (0.0, radius_mm);
    if tip.height_mm(hi).is_some_and(|h| h < rise_mm) {
        return radius_mm;
    }
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if tip.height_mm(mid).is_some_and(|h| h < rise_mm) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// A carve on the model's surface as the generator and the export
/// safety pass both make it from the project: its carved surface, its
/// design, its depth and its bit.
#[derive(Debug, Clone)]
pub struct OnSurface {
    /// The carve.
    pub op: OperationId,
    /// The surface its depths are measured from.
    pub carved: CarvedSurface,
    /// What it carves, placed: on the female, outside it the tool stays
    /// above the surface (S35).
    pub design: Vec<Region>,
    /// Where its tool may go below its start surface, down to its floor
    /// (S35): the design on the female; on the male everything round the
    /// plug, the plug's mirrored outline the one place it may not.
    pub allowed: Vec<Region>,
    /// Its depth below its start surface, mm: an Inlay's `depth_mm`, a
    /// V-Carve's flat depth, or the bit's cutting height without one; on
    /// a male, its plug depth `P`.
    pub depth_mm: f64,
    /// How far below the carved surface its start surface is, mm: 0, and
    /// `D − G` on a male (capability 210).
    pub below_mm: f64,
    /// How far below its start surface it may cut inside the design, mm
    /// (S35): `depth_mm`, and on a male with a clean-up pass `P + c`.
    pub floor_mm: f64,
    /// Its bit's profile.
    pub profile: BitProfile,
    /// An Inlay's glue gap, mm, for `inlay_floor_stepped`.
    pub glue_gap_mm: Option<f64>,
}

impl OnSurface {
    /// The carve on the model's surface `op` is, in `project`: `None` for
    /// an operation that is not one (a flat carve, or another kind).
    ///
    /// # Errors
    ///
    /// What the design and the surface refuse
    /// ([`CarvedSurface::of_carve`]); an unknown tool, or one that is not
    /// a usable V-bit or tapered ball nose; an Inlay's unset values;
    /// [`CamError::InlaySurfaceStartDepth`] for a V-Carve with a start
    /// depth.
    pub fn of(project: &Project, op: &Operation) -> Result<Option<Self>, CamError> {
        Self::on_board(project, op, dc_project::Board::Female)
    }

    /// [`OnSurface::of`] on `board`: on [`dc_project::Board::Male`],
    /// `project` is the male's own ([`male::Male::project`], which holds
    /// the plug's face, the area and the Inlay on the face) and the carve
    /// is the male's: the plug's surround, from the face less `D − G`,
    /// `P` deep, and with a clean-up pass `P + c` at most.
    ///
    /// # Errors
    ///
    /// As [`OnSurface::of`].
    pub fn on_board(
        project: &Project,
        op: &Operation,
        board: dc_project::Board,
    ) -> Result<Option<Self>, CamError> {
        if board == dc_project::Board::Male {
            let Operation::Inlay(inlay) = op else {
                return Ok(None);
            };
            if inlay.surface.is_none() {
                return Ok(None);
            }
            return Self::male(project, &inlay.id).map(Some);
        }
        let mut ignored = Vec::new();
        let (id, models, tool, design, depth_mm, glue_gap_mm, clearing) = match op {
            Operation::VCarve(carve) if !carve.surface_models.is_empty() => {
                if carve.start_depth_mm.abs() > EPS_MM {
                    return Err(CamError::InlaySurfaceStartDepth {
                        op: carve.id.clone(),
                        start_depth_mm: carve.start_depth_mm,
                    });
                }
                let tool = tool_of(project, &carve.id, &carve.tool)?;
                let design =
                    crate::vcarve::carve_regions(project, &carve.id, &carve.targets, &mut ignored)?
                        .regions;
                let depth_mm = match carve.flat_depth_mm {
                    Some(d) => d,
                    None => crate::vcarve::cutting_height_mm(tool)
                        .ok_or_else(|| CamError::internal("a V-bit has no cutting height"))?,
                };
                (
                    &carve.id,
                    &carve.surface_models,
                    tool,
                    design,
                    depth_mm,
                    None,
                    &carve.clearing,
                )
            }
            Operation::Inlay(inlay) => {
                let Some(surface) = &inlay.surface else {
                    return Ok(None);
                };
                let tool = tool_of(project, &inlay.id, &inlay.tool)?;
                let side =
                    crate::inlay::side(project, inlay, dc_project::Board::Female, &mut ignored)?;
                let depth_mm = inlay
                    .depth_mm
                    .ok_or_else(|| CamError::internal("an Inlay's depth is unset"))?;
                (
                    &inlay.id,
                    &surface.models,
                    tool,
                    side.targets.regions,
                    depth_mm,
                    inlay.glue_gap_mm,
                    &inlay.clearing,
                )
            }
            _ => return Ok(None),
        };
        let profile = crate::vcarve::checked_bit(id, tool)?.profile;
        let wall_mm = profile.half_width_mm(depth_mm);
        let mut radius_mm = tool.diameter_mm / 2.0;
        for pass in clearing {
            radius_mm = radius_mm.max(tool_of(project, id, &pass.tool)?.diameter_mm / 2.0);
        }
        let carved =
            CarvedSurface::of_carve(project, id, models, &design, wall_mm, wall_mm + radius_mm)?;
        Ok(Some(Self {
            op: id.clone(),
            carved,
            allowed: design.clone(),
            design,
            depth_mm,
            below_mm: 0.0,
            floor_mm: depth_mm,
            profile,
            glue_gap_mm,
        }))
    }

    /// The male carve of Inlay `id` in `project`, the male's own project
    /// ([`OnSurface::on_board`]).
    fn male(project: &Project, id: &OperationId) -> Result<Self, CamError> {
        let inlay = project
            .operations
            .iter()
            .find_map(|o| match o {
                Operation::Inlay(inlay) if &inlay.id == id => Some(inlay),
                _ => None,
            })
            .ok_or_else(|| CamError::UnknownOperation { op: id.clone() })?;
        let surface = inlay
            .surface
            .as_ref()
            .ok_or_else(|| CamError::internal("a male on the surface of an Inlay on none"))?;
        let tool = tool_of(project, id, &inlay.tool)?;
        let mut ignored = Vec::new();
        let side =
            crate::inlay::side_on_board(project, inlay, dc_project::Board::Male, &mut ignored)?;
        let (depth_mm, glue_gap_mm, plug_depth_mm) =
            crate::inlay::depths_mm(project, inlay, dc_project::Board::Male)?;
        let profile = crate::vcarve::checked_bit(id, tool)?.profile;
        let wall_mm = profile.half_width_mm(plug_depth_mm);
        let mut radius_mm = tool.diameter_mm / 2.0;
        for pass in &inlay.clearing {
            radius_mm = radius_mm.max(tool_of(project, id, &pass.tool)?.diameter_mm / 2.0);
        }
        let design = side.targets.regions;
        // On the male only the plug is kept (S35): its surround, the
        // band's edge and the board past it may be cut to the floor.
        let allowed = dc_geometry::difference(
            &offset_regions(&design, MALE_ROOM_MM)?,
            &side.design,
            project.flatten_tolerance_mm,
        );
        let carved = CarvedSurface::of_carve(
            project,
            id,
            &surface.models,
            &design,
            wall_mm,
            wall_mm + radius_mm,
        )?;
        Ok(Self {
            op: id.clone(),
            carved,
            design,
            allowed,
            depth_mm: plug_depth_mm,
            below_mm: depth_mm - glue_gap_mm,
            floor_mm: plug_depth_mm + surface.clean_up_mm.unwrap_or(0.0),
            profile,
            glue_gap_mm: Some(glue_gap_mm),
        })
    }

    /// The S35 rule of this carve.
    #[must_use]
    pub fn rule(&self) -> InDesign<'_> {
        InDesign {
            carved: &self.carved,
            design: &self.allowed,
            below_mm: self.below_mm,
            floor_mm: self.floor_mm,
        }
    }
}

/// `runs`, the flat carve `on` names, re-heighted onto its carved
/// surface (capabilities 205–208): the slope rule applied (its warning
/// to `warnings`), every run taken through its map ([`reheight`]: the
/// bit's walls, the clearing passes dropped), an end mill's steps on the
/// curved floor warned of when over half the glue gap, and every run
/// held to S35 ([`check_in_design`]) before it is returned.
///
/// # Errors
///
/// [`CarvedSurface::check_slope`]'s refusal; a run's tool unknown or
/// without rates; and [`CamError::CarveOffSurface`] for a run S35
/// refuses, a defect.
pub(crate) fn onto_surface(
    project: &Project,
    on: &OnSurface,
    runs: Vec<ToolRun>,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<ToolRun>, CamError> {
    onto_surface_lowered(project, on, runs, 0.0, warnings)
}

/// [`onto_surface`] with every run's start surface `lowered_mm` further
/// down: the male's clean-up pass, its clearing passes again with their
/// floor `c` lower (capability 210).
///
/// # Errors
///
/// As [`onto_surface`].
pub(crate) fn onto_surface_lowered(
    project: &Project,
    on: &OnSurface,
    runs: Vec<ToolRun>,
    lowered_mm: f64,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<ToolRun>, CamError> {
    let op = &on.op;
    let carved = &on.carved;
    let grown = offset_regions(&on.design, on.profile.half_width_mm(on.depth_mm))?;
    if let Some(steep) = carved.check_slope(op, &on.profile, &grown)? {
        warnings.push(steep);
    }
    let rule = on.rule();
    let mut out = Vec::with_capacity(runs.len());
    for run in runs {
        let tool = tool_of(project, op, &run.tool)?;
        let rates = rates_of(tool)?;
        let tip = Tip::of(tool)?;
        let follow = match run.label {
            RunLabel::Clearing(_) | RunLabel::CleanUp(_) => Follow::Drop { tip },
            _ => Follow::Wall {
                profile: on.profile,
            },
        };
        // The flat carve's start plane is its start surface's on a level
        // surface: the stock top less `below_mm`.
        let sigma = Sigma {
            carved,
            follow,
            start_plane_z_mm: carved.top_z_mm() - on.below_mm,
            below_mm: on.below_mm + lowered_mm,
        };
        let toolpath = reheight(
            &run.toolpath,
            &sigma,
            rates.plunge_mm_min,
            project.flatten_tolerance_mm,
        )?;
        if let Some(found) = check_in_design(&toolpath, &tip, &rule, 0.0)? {
            return Err(CamError::CarveOffSurface {
                op: op.clone(),
                x_mm: found.at.x,
                y_mm: found.at.y,
                z_mm: found.at.z,
                below_mm: found.below_mm,
            });
        }
        if let (RunLabel::Clearing(_), Some(gap_mm), true) =
            (&run.label, on.glue_gap_mm, tool.cutter.is_flat())
        {
            let step_over_mm = tool.step_over_fraction.map(|f| f * tool.diameter_mm);
            let slope = carved
                .steepest(&on.design)
                .map(|(_, deg)| deg.to_radians().tan());
            if let (Some(step_over_mm), Some(slope)) = (step_over_mm, slope) {
                let step_mm = step_over_mm * slope;
                if step_mm > gap_mm / 2.0 {
                    warnings.push(Warning::InlayFloorStepped {
                        op: op.clone(),
                        tool: tool.id.clone(),
                        step_mm,
                    });
                }
            }
        }
        out.push(ToolRun { toolpath, ..run });
    }
    Ok(out)
}
