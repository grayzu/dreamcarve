// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Whether a surface operation cuts a model free
//! (`surface_frees_model`; phase 7 functional spec, capability 148; the
//! maintainer's decision of 2026-12-06). No upstream.
//!
//! A model is cut free when the cut round it reaches the stock's bottom
//! all the way round its outline: no stretch of the outline is left
//! joined to the stock standing beside it, at any height. It is worked
//! out from the [`Surface`] alone, the one the generator cuts on and
//! the safety pass makes again, and not from a simulation (S22).
//!
//! **How.** The targets' united outline is in parts, each one piece of
//! material. Round the outer edge of a part, every [`ASK_EVERY_MM`] or
//! less, the point where the cutter's centre runs along the model's
//! side is asked: the outline's point moved outwards by the cutter's
//! radius and what the operation leaves beside the models. There:
//!
//! - off the stock, nothing joins the model to anything;
//! - where the cutter may not be ([`Surface::domain_holds`]: a shape
//!   kept out of, a neighbouring model, a boundary's or a recess's
//!   edge), the stock stands and holds the model;
//! - else the cut goes down to the lowest the tip may be there: the
//!   operation's floor, a tab's top where a tab of a Profile round the
//!   model stands (or, in a project cut from two sides, a tab of the
//!   model's own), and where the surface continues beside the models (a
//!   heightmap's edge, the meshes' rim to the model's edge) that
//!   height, with what a rough leaves above the models. A cut that
//!   leaves less than [`FREE_SKIN_MM`] of stock under it holds nothing.
//!
//! A part is free when the cut goes through at every point asked, and
//! every target in it is named. A point in a notch of the outline
//! narrower than the cutter is not asked: what stands there stands on
//! the model.
//!
//! So *Around the model, down to its base* frees a model that stands on
//! the stock's bottom; *To the model's edge* frees one only when it is
//! widest at its very foot (a cone, a drafted wall), whose rim is the
//! bottom; a tab on a Profile round the model, a skin under it, or
//! stock kept beside it, holds it.
//!
//! Y-up: which side of the outline is outside is asked of the outline
//! (a point just off it), so no winding is read.
//!
//! # A part cut from two sides is never left loose (S29)
//!
//! [`holding`] says, for a project cut from two sides with enabled
//! operations on both, how each model is joined to the standing stock
//! after each operation, and which operation frees it when
//! nothing does (two-sided functional spec, capability 164; design
//! addendum, "The part is never left loose"). It is worked out from the
//! project alone, from what each operation may cut, and reads no
//! simulation (S22). A model that nothing holds is
//! [`CamError::PartLoose`], which stops every export; a model held in
//! one short place is the warning `part_on_one_tab`.
//!
//! **What is asked.** The stock is cut, in cut order (the top's
//! operations in list order, then the bottom's), into square cells
//! ([`CELL_MM`]) seen from above, each keeping one span of height:
//! from the highest any bottom side operation cuts it up to, to the
//! lowest any top side one cuts it down to. **Every** enabled
//! operation of both sides is cut in, whatever it names:
//!
//! - a surface operation, in its own side's view, as it leaves the
//!   lowest of the cell's middle and corners (corners over a model are
//!   the part, and not asked): nothing where no part of its cutter can
//!   be over them; a tab's top where they are in a tab's own material
//!   (a model tab's bar, or a Profile tab's kerf strip on one of its
//!   targets); else its floor, or beside the models *to the model's
//!   edge* the edge line less *Past the edge line* (with what a rough
//!   leaves above);
//! - any other operation as what it may sweep, in project space: a
//!   Profile everything within its tool's diameter (and a lead's arc) of
//!   its targets' outlines, either side, to its depth, but its own
//!   side's placed tabs it rises over, to their tops, where a tab spans
//!   the whole cell; a Pocket and a Bore the inside of their closed
//!   targets, to their depth; a Drill its tool's disc at each target's
//!   middle; an Engrave its tool's radius either side of its paths, to
//!   its depth; a V-Carve, an Inlay's female cut and a Photo V-Carve
//!   their areas and a tool's width beyond, through the stock.
//!
//! **Held** at a point of a model's outline, after an operation, when the
//! cell of standing stock beside it (the first outward whose middle is
//! more than [`FIRST_COLUMN_MM`] from every model's outline) is joined to
//! the **remainder**: the cells along the stock's outer border that no
//! operation so far may cut, which the stock is held by. Joined is
//! through cells, across their sides, in no model, each keeping
//! [`FREE_SKIN_MM`] of web and sharing that much height with the one
//! before. So a model is held only through stock that is itself held:
//! an island a Profile round a drawn outline cuts free holds nothing,
//! whatever joins the model to it. A stretch of held points
//! [`HOLD_LEAST_MM`] long or more holds the model; shorter stretches
//! hold nothing.
//!
//! **Where it errs, it errs towards loose.** A fin or a fillet a ball
//! leaves beside the edge line, or beside a tab, is never counted: only
//! what no tip may cut is. Every swept footprint is grown by half a
//! cell's diagonal, and a Profile's tab is shrunk by it. A Profile is
//! taken to cut either side of its outlines, and with a lead all round
//! them; a V-Carve, an Inlay and a Photo V-Carve through the stock; a
//! cell any operation may touch on the border is no remainder, so a cut
//! of the whole stock leaves no remainder. A tab between two models
//! holds neither.

use super::boundary::{self, BOUNDARY_TOLERANCE_MM};
use super::{DOMAIN_REACH_MM, Surface, kept};
use crate::context::{check_diameter, cut_depth_mm, thickness_mm, tool_of};
use crate::error::CamError;
use crate::targets::target_profiles;
use crate::warning::Warning;
use dc_geometry::{
    Contour, Point, Polyline, Rect, Region, Vec2, area_mm2, intersection, nearest_point, nest,
};
use dc_project::Depth;
use dc_project::{
    Face, FeatureInstance, InstanceId, Operation, OperationId, ProfileOp, Project, Side, SideError,
    TabShape, ToolId, Turn,
};

/// A skin of stock under a cut thinner than this holds nothing, mm. The
/// project's own measure of a through cut is exact (a depth within
/// `EPS_MM` of the thickness), but a rim is read from a mesh's faces
/// and stands a facet's rise above a model's true foot: 0.05 mm on the
/// tests' ball, more on a wall with a degree of draft. It is also the
/// least web that holds a part cut from two sides (S29; agreed by the
/// maintainer on 2026-12-06).
pub(crate) const FREE_SKIN_MM: f64 = 0.2;

/// How far apart, at most, the outline is asked, mm: narrower than any
/// tab, and twice a stretch of the rim. Also how far apart the columns
/// of stock outward of the outline are asked.
const ASK_EVERY_MM: f64 = 0.5;

/// How far off the outline a point is asked which side it is on, mm.
const SIDE_PROBE_MM: f64 = 1e-3;

/// A stretch of outline joined to the stock that is shorter than this
/// holds nothing, mm (S29; agreed by the maintainer on 2026-12-06).
pub const HOLD_LEAST_MM: f64 = 2.0;

/// One held stretch shorter than this share of the outline is one tab,
/// which a part can swing on (`part_on_one_tab`; design addendum, open
/// question 9).
pub const ONE_PLACE_SHARE: f64 = 0.25;

/// How far outside the outline the stock beside it is first asked, mm:
/// past the thousandth of a millimetre the outline's booleans keep.
const FIRST_COLUMN_MM: f64 = 0.05;

/// How much nearer than its radius a cutter is taken to come to a
/// column it does not reach, mm.
const REACH_SLACK_MM: f64 = 0.05;

/// How far past its domain a Surface Rough is taken to clear, mm: more
/// than a level's section passes it by.
const ROUGH_PAST_MM: f64 = 0.5;

/// The side of a cell of the stock [`holding`] asks, mm.
const CELL_MM: f64 = 0.5;

/// The most cells [`holding`] asks of a stock: larger cells on a larger
/// stock.
const MOST_CELLS: usize = 16_000_000;

/// What a surface operation leaves beside its models at a point of
/// their outline ([`Surface::left_beside`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Beside {
    /// The point the cutter's centre runs at is off the stock: nothing
    /// is there to join the model to anything.
    OffStock,
    /// The point is in a notch of the outline narrower than the cutter:
    /// what stands there stands on the model.
    Notch,
    /// The cutter may not be there: the stock stands.
    Stands,
    /// The cut goes down to `z_mm` above the stock bottom there, the
    /// lowest the tip may be.
    CutTo {
        /// The lowest the tip may be, mm above the stock bottom.
        z_mm: f64,
    },
}

/// A point the outer edge of an outline is asked at.
#[derive(Debug, Clone, Copy)]
struct Asked {
    /// The point of the outline.
    on: Point,
    /// Outward across the outline there: a unit vector.
    outward: Vec2,
    /// Where the piece of outline the point is the middle of starts, mm
    /// along the outline from its first vertex.
    from_mm: f64,
    /// How long that piece is, mm.
    piece_mm: f64,
}

/// The points round the outer edge of `part` that are asked: the middle
/// of every piece of it [`ASK_EVERY_MM`] long or less, never a corner.
fn asked_round(part: &Region) -> Vec<Asked> {
    let mut asked = Vec::new();
    let mut from_mm = 0.0;
    for segment in part.outer().polyline().segments() {
        let length_mm = segment.length_mm();
        if !(length_mm.is_finite() && length_mm > 0.0) {
            continue;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a whole number from 1 to a million"
        )]
        let pieces = (length_mm / ASK_EVERY_MM).ceil().clamp(1.0, 1e6) as u32;
        let piece_mm = length_mm / f64::from(pieces);
        for k in 0..pieces {
            // The middle of each piece: never a corner.
            let along_mm = length_mm * (f64::from(k) + 0.5) / f64::from(pieces);
            let Some((on, heading)) = segment.point_at(along_mm) else {
                continue;
            };
            let reach = heading.x.hypot(heading.y);
            if !(reach.is_finite() && reach > 0.0) {
                continue;
            }
            // Across the outline, one way and the other.
            let (ax, ay) = (heading.y / reach, -heading.x / reach);
            let inside = Point::new(on.x + ax * SIDE_PROBE_MM, on.y + ay * SIDE_PROBE_MM);
            let side = if part.contains_point(inside) {
                -1.0
            } else {
                1.0
            };
            asked.push(Asked {
                on,
                outward: Vec2::new(side * ax, side * ay),
                from_mm: from_mm + piece_mm * f64::from(k),
                piece_mm,
            });
        }
        from_mm += length_mm;
    }
    asked
}

impl Surface {
    /// The warnings for the models the operation cuts free (module
    /// docs), in the targets' order; none for a surface with nothing to
    /// cut.
    pub(crate) fn frees(&self) -> Vec<Warning> {
        if !self.warnings.is_empty() || self.floor_z_mm >= FREE_SKIN_MM {
            return Vec::new();
        }
        let free: Vec<&Region> = self
            .outline
            .iter()
            .filter(|part| self.cut_free(part))
            .collect();
        if free.is_empty() {
            return Vec::new();
        }
        self.targets
            .iter()
            .filter(|target| {
                free.iter().any(|part| {
                    let shared = intersection(
                        &target.outline,
                        std::slice::from_ref(*part),
                        BOUNDARY_TOLERANCE_MM,
                    );
                    area_mm2(&shared) > 0.5 * area_mm2(&target.outline)
                })
            })
            .map(|target| Warning::SurfaceFreesModel {
                op: self.op.clone(),
                instance: target.instance.clone(),
                to_edge: self.to_edge,
            })
            .collect()
    }

    /// True when the cut round `part`, one piece of the targets'
    /// outline, goes through the stock at every point asked round its
    /// outer edge, and at least one is asked.
    fn cut_free(&self, part: &Region) -> bool {
        let mut asked = 0_u32;
        for at in asked_round(part) {
            match self.beside(std::slice::from_ref(part), at.on, at.outward) {
                // What stands in a notch stands on the model: not asked.
                Beside::Notch => {}
                Beside::OffStock => asked += 1,
                Beside::Stands => return false,
                Beside::CutTo { z_mm } => {
                    if z_mm >= FREE_SKIN_MM {
                        return false;
                    }
                    asked += 1;
                }
            }
        }
        asked > 0
    }

    /// What the operation leaves beside its models at the point `at` of
    /// their outline, looking `outward` (a unit vector across the
    /// outline, away from the model), where its cutter's centre runs
    /// along the model's side: the point moved outward by the cutter's
    /// radius and what the operation leaves beside the models.
    ///
    /// The height is the lowest the tip may be there: the operation's
    /// floor, a tab's top where one stands, and where the surface
    /// continues beside the models that height, with what a rough leaves
    /// above the models.
    #[must_use]
    pub fn left_beside(&self, at: Point, outward: Vec2) -> Beside {
        self.beside(&self.outline, at, outward)
    }

    /// [`Surface::left_beside`], where a notch is one of `parts`.
    fn beside(&self, parts: &[Region], at: Point, outward: Vec2) -> Beside {
        let p = Point::new(
            at.x + outward.x * self.beside_mm,
            at.y + outward.y * self.beside_mm,
        );
        if parts.iter().any(|part| part.contains_point(p)) {
            return Beside::Notch;
        }
        if !self.reach.stock.iter().any(|r| r.contains_point(p)) {
            return Beside::OffStock;
        }
        if !self.domain_holds(p, DOMAIN_REACH_MM) {
            return Beside::Stands;
        }
        Beside::CutTo {
            z_mm: self.lowest_beside(p, self.floor_within(p, 0.0)),
        }
    }

    /// The lowest the tip may be at `p` over a floor at `floor_mm`:
    /// where the surface continues beside the models that height, with
    /// what a rough leaves above the models, when it is higher.
    fn lowest_beside(&self, p: Point, floor_mm: f64) -> f64 {
        self.continued_at(p)
            .map_or(floor_mm, |z_mm| (z_mm + self.leave_above_mm).max(floor_mm))
    }

    /// How high the operation leaves the column of stock at `q`, a point
    /// outside its models' outline, mm above the stock bottom as its
    /// view has it; `None` where no part of its cutter can be over the
    /// column, so that it cuts nothing of it. `reach` is
    /// [`Surface::cutter_reach`]'s.
    ///
    /// A column in a tab's own material (the footprint without the
    /// cutter's radius, which no cutter's edge enters under the tab's
    /// top) stands to the tab's top. Any other is taken to be cut to
    /// the lowest the tip may be at it: the operation's floor, or where
    /// the surface continues beside the models, that height, which is
    /// part of the surface every strategy's cutter is dropped on, so no
    /// part of a cutter goes under it. What a ball leaves above that
    /// beside a wall, and the ridges between passes, are not counted.
    fn column_stands(&self, reach: &kept::Outline, rough: bool, q: Point) -> Option<f64> {
        let radius_mm = self.tip.radius_mm();
        // A finish's cutter is over everything within its radius of
        // where its centre may be. A rough clears levels inside its
        // domain (`rough::body`), which a level's section may pass by
        // what thinning it cost.
        let past_mm = if rough {
            ROUGH_PAST_MM
        } else {
            radius_mm + REACH_SLACK_MM
        };
        let reached = reach.contains(q)
            || reach
                .edge_distance_mm(q)
                .is_some_and(|d_mm| d_mm <= past_mm);
        if !reached {
            return None;
        }
        let tab_mm = self
            .tabs
            .iter()
            .filter(|tab| tab.top_z_mm > self.floor_z_mm && tab.stands_at(q))
            .map(|tab| tab.top_z_mm)
            .fold(f64::NEG_INFINITY, f64::max);
        let lowest_mm = self.lowest_beside(q, self.floor_z_mm);
        Some(lowest_mm.max(tab_mm).min(self.stock_top_z_mm))
    }

    /// The edges of where the cutter's centre may be, indexed for
    /// [`Surface::column_stands`]; `None` for a domain that encloses
    /// nothing.
    fn cutter_reach(&self) -> Option<kept::Outline> {
        kept::Outline::of(
            &self.domain,
            self.tip.radius_mm().max(ROUGH_PAST_MM) + 2.0 * REACH_SLACK_MM + DOMAIN_REACH_MM,
        )
    }
}

/// How a model cut from two sides is joined to the standing stock once
/// every operation is cut ([`Holding::verdict`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// At every point of its outline: a skin.
    AllRound,
    /// Along this many stretches of its outline.
    Places(usize),
    /// Along one stretch shorter than [`ONE_PLACE_SHARE`] of its
    /// outline: it can swing on it.
    OnePlace,
    /// Nowhere: the part is loose.
    Loose,
}

/// What a part [`holding`] asks of is: a model, or a closed drawn
/// outline an operation cuts round from outside (twins-and-through
/// functional spec, capability 223, S36).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// A model.
    Model,
    /// A part of drawn shapes, with the Profile that cuts round it,
    /// whose tabs hold it; `None` for an island only a Pocket clears
    /// round.
    Shape {
        /// The Profile whose tabs *Place tabs* goes to.
        profile: Option<OperationId>,
    },
}

/// How one model that operations of both sides cut round is held
/// ([`holding`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Holding {
    /// The model's instance.
    pub instance: InstanceId,
    /// The instance's name.
    pub name: String,
    /// How long its outline's outer edge is, mm. Of the piece of the
    /// outline that is held least, when it is in several.
    pub perimeter_mm: f64,
    /// The stretches of the outline still joined to the stock after
    /// every operation, each from and to, mm along it from its first
    /// vertex; a stretch through the first vertex ends past the
    /// outline's length.
    pub held: Vec<(f64, f64)>,
    /// How it is held after the last operation.
    pub verdict: Held,
    /// The first operation, in cut order, after which nothing holds it;
    /// `None` when something always does.
    pub freed_by: Option<OperationId>,
    /// Whether it is a model or a part of drawn shapes.
    pub part: Part,
}

impl Holding {
    /// The error for a model nothing holds, on the operation that frees
    /// it; `None` for one that is held.
    #[must_use]
    pub fn loose(&self, project: &Project) -> Option<CamError> {
        if self.verdict != Held::Loose {
            return None;
        }
        let op = self.freed_by.clone()?;
        let name = project
            .operations
            .iter()
            .find(|o| o.id() == &op)
            .map(|o| o.name().to_owned())
            .unwrap_or_default();
        if let Part::Shape { profile } = &self.part {
            return Some(CamError::ShapeLoose {
                op,
                instance: self.instance.clone(),
                instance_name: self.name.clone(),
                profile: profile.clone(),
            });
        }
        Some(CamError::PartLoose {
            op,
            name,
            instance: self.instance.clone(),
            instance_name: self.name.clone(),
        })
    }

    /// The warning for a model held in one short place.
    #[must_use]
    pub fn on_one_tab(&self) -> Option<Warning> {
        (self.verdict == Held::OnePlace).then(|| Warning::PartOnOneTab {
            instance: self.instance.clone(),
            instance_name: self.name.clone(),
            held_mm: self.held.iter().map(|(from, to)| to - from).sum(),
        })
    }
}

/// How each model of `project` is held after each enabled operation of
/// both sides, in the instances' order, from the project alone (module
/// docs; S29, S22). None for a project cut from one side, and none
/// while every enabled operation is on one side: what that side alone
/// frees is `surface_frees_model`'s.
///
/// # Errors
///
/// What stops an enabled operation of either side from being read: as
/// [`Surface::of_rough`] and [`Surface::of_finish`] for a surface
/// operation; an unknown tool or target, a tool of no diameter, a
/// target that cannot be placed, or a missing depth for the others. A
/// caller that writes programs refuses on any of them: what cannot be
/// read is not known to hold.
pub fn holding(project: &Project) -> Result<Vec<Holding>, CamError> {
    if !project.stock.sides.is_two() {
        return Ok(Vec::new());
    }
    // A Profile's tab request holds as the tabs it places do, as every
    // generator and the safety pass place it (ADR-0005): a part of drawn
    // shapes is held by them (capability 223).
    let placed = if project
        .operations
        .iter()
        .any(|o| matches!(o, Operation::Profile(p) if p.enabled && p.tabs.is_some()))
    {
        Some(crate::placed_tabs::place_requests(project)?.0)
    } else {
        None
    };
    let project = placed.as_ref().unwrap_or(project);
    let thickness_mm = thickness_mm(project)?;
    let turn = Turn::of(project).map_err(no_view)?;
    // Cut order: the top's operations in list order, then the bottom's.
    // Every enabled operation, whatever it names (open question 8).
    let mut cuts = Vec::new();
    for face in [Face::Top, Face::Bottom] {
        let view = project.on_side(face).map_err(no_view)?;
        for operation in view.operations.iter().filter(|o| o.enabled()) {
            cuts.push(Cutting::of(project, &view, face, operation, thickness_mm)?);
        }
    }
    let both = [Face::Top, Face::Bottom]
        .iter()
        .all(|face| cuts.iter().any(|cut| cut.face == *face));
    let models: Vec<&FeatureInstance> = project
        .instances
        .iter()
        .filter(|i| is_model(project, i))
        .collect();
    let Some(first) = cuts.first() else {
        return Ok(Vec::new());
    };
    // The parts of drawn shapes (capability 223, S36), asked as models
    // are.
    let drawn = drawn_parts(project)?;
    if !both || (models.is_empty() && drawn.is_empty()) {
        return Ok(Vec::new());
    }
    let mut entries: Vec<(&FeatureInstance, Part)> = Vec::new();
    let mut outlines = Vec::with_capacity(models.len() + drawn.len());
    let mut every = Vec::new();
    for instance in &models {
        let parts = boundary::model_outline(project, &first.op, &instance.id)?;
        every.extend(parts.iter().cloned());
        outlines.push(parts);
        entries.push((instance, Part::Model));
    }
    // A drawn part's inside is stock the operations may cut, not a
    // model's solid: it is not marked as the part, so a part inside
    // another, or a model inside a frame, is asked as before.
    for shape in drawn {
        outlines.push(shape.regions);
        entries.push((
            shape.instance,
            Part::Shape {
                profile: shape.profile,
            },
        ));
    }
    let mut stock = Grid::of(
        project.stock.width_mm,
        project.stock.height_mm,
        thickness_mm,
        kept::Outline::of(&every, DOMAIN_REACH_MM),
    );
    let count = cuts.len();
    let mut asks: Vec<Vec<PartAsked>> = outlines
        .iter()
        .map(|parts| {
            parts
                .iter()
                .map(|part| {
                    let asked = asked_round(part);
                    let cells = asked.iter().map(|at| stock.beside(at)).collect();
                    PartAsked {
                        freed: vec![count; asked.len()],
                        asked,
                        cells,
                    }
                })
                .collect()
        })
        .collect();
    for (k, cut) in cuts.iter().enumerate() {
        stock.cut(cut, &turn);
        let reached = stock.reached();
        for part in asks.iter_mut().flatten() {
            for (cell, freed) in part.cells.iter().zip(part.freed.iter_mut()) {
                let joined = cell.is_some_and(|c| reached.get(c).copied().unwrap_or(false));
                if *freed == count && !joined {
                    *freed = k;
                }
            }
        }
    }
    let mut all = Vec::with_capacity(entries.len());
    for ((instance, kind), parts) in entries.iter().zip(&asks) {
        // The piece of the outline held least says how the model is held.
        let mut worst: Option<Holding> = None;
        for part in parts {
            let found = held_part(instance, kind, part, &cuts);
            if worst.as_ref().is_none_or(|w| rank(&found) < rank(w)) {
                worst = Some(found);
            }
        }
        all.push(worst.unwrap_or_else(|| Holding {
            // A model with no outline is joined to nothing that is known.
            instance: instance.id.clone(),
            name: instance.name.clone(),
            perimeter_mm: 0.0,
            held: Vec::new(),
            verdict: Held::Loose,
            freed_by: Some(first.op.clone()),
            part: kind.clone(),
        }));
    }
    Ok(all)
}

/// The errors of [`holding`]: one for each model of `project` that
/// nothing holds, on the operation that frees it. What every path to a
/// written program asks (S29).
///
/// # Errors
///
/// As [`holding`].
pub fn loose_parts(project: &Project) -> Result<Vec<CamError>, CamError> {
    Ok(holding(project)?
        .iter()
        .filter_map(|held| held.loose(project))
        .collect())
}

/// A part of drawn shapes [`holding`] asks of (capability 223).
struct DrawnPart<'p> {
    /// Its instance.
    instance: &'p FeatureInstance,
    /// Its outline, placed in project space, in pieces.
    regions: Vec<Region>,
    /// The Profile that cuts round it, whose tabs hold it.
    profile: Option<OperationId>,
}

/// The parts of drawn shapes of `project` (capability 223, S36): each
/// closed drawn outline, not a model's, that an enabled operation of
/// either side cuts round from outside: the targets of a Profile set
/// *Outside* or *On the line*, and the islands of a Pocket's targets
/// (a hole of their nested outlines, which the Pocket clears round).
/// One entry per instance, in the operations' order, with the first
/// Profile that cuts round it.
///
/// # Errors
///
/// What stops a target from being placed.
fn drawn_parts(project: &Project) -> Result<Vec<DrawnPart<'_>>, CamError> {
    let mut found: Vec<DrawnPart<'_>> = Vec::new();
    let drawn = |id: &InstanceId| {
        project
            .instances
            .iter()
            .find(|i| &i.id == id)
            .filter(|i| !is_model(project, i))
    };
    // The closed outlines of `targets` placed, nested.
    let nested = |op: &OperationId, targets: &[InstanceId]| -> Result<Vec<Region>, CamError> {
        let contours: Vec<Contour> = placed_paths(project, op, targets)?
            .into_iter()
            .filter(Polyline::is_closed)
            .filter_map(|path| Contour::new(path).ok())
            .collect();
        Ok(nest(contours)
            .map(|(regions, _)| regions)
            .unwrap_or_default())
    };
    for operation in project.operations.iter().filter(|o| o.enabled()) {
        match operation {
            Operation::Profile(op) if matches!(op.side, Side::Outside | Side::OnLine) => {
                for target in &op.targets {
                    let Some(instance) = drawn(target) else {
                        continue;
                    };
                    if let Some(known) = found.iter_mut().find(|d| d.instance.id == *target) {
                        known.profile.get_or_insert_with(|| op.id.clone());
                        continue;
                    }
                    let regions = nested(&op.id, std::slice::from_ref(target))?;
                    // A cut-out the size of the board, whose cut reaches the
                    // stock's edge, is held by what holds the board, not by
                    // stock beside it: it is not asked (the design
                    // addendum's open question 6).
                    // As far as the check takes the Profile to cut: its
                    // tool's width and a lead's arc either side, and a cell.
                    let lead_mm = op.lead.as_ref().map_or(0.0, |lead| {
                        2.0 * lead.radius_mm.abs() + lead.overcut_mm.abs()
                    });
                    let reach_mm = tool_of(project, &op.id, &op.tool)
                        .map_or(0.0, |tool| tool.diameter_mm)
                        + lead_mm
                        + 2.0 * CELL_MM;
                    if !regions.is_empty() && inside_stock(project, &regions, reach_mm) {
                        found.push(DrawnPart {
                            instance,
                            regions,
                            profile: Some(op.id.clone()),
                        });
                    }
                }
            }
            Operation::Pocket(op) => {
                for target in &op.targets {
                    let Some(instance) = drawn(target) else {
                        continue;
                    };
                    if found.iter().any(|d| d.instance.id == *target) {
                        continue;
                    }
                    let islands: Vec<Contour> = nested(&op.id, std::slice::from_ref(target))?
                        .iter()
                        .flat_map(|region| region.holes().iter().cloned())
                        .filter_map(|hole| {
                            // A hole runs clockwise: as an outline of its own,
                            // the other way round.
                            Contour::new(hole.polyline().reversed()).ok()
                        })
                        .collect();
                    let regions = nest(islands).map(|(r, _)| r).unwrap_or_default();
                    if !regions.is_empty() {
                        found.push(DrawnPart {
                            instance,
                            regions,
                            profile: None,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    Ok(found)
}

/// Whether every piece of `regions`, grown by `by_mm`, lies on the
/// stock, seen from above.
fn inside_stock(project: &Project, regions: &[Region], by_mm: f64) -> bool {
    let (w, h) = (project.stock.width_mm, project.stock.height_mm);
    regions.iter().all(|region| {
        region.outer().polyline().bounds().is_some_and(|b| {
            b.min.x - by_mm >= 0.0
                && b.min.y - by_mm >= 0.0
                && b.max.x + by_mm <= w
                && b.max.y + by_mm <= h
        })
    })
}

/// True when `instance` is of a model.
fn is_model(project: &Project, instance: &FeatureInstance) -> bool {
    project
        .definitions
        .get(&instance.definition)
        .is_some_and(|d| d.model.is_some())
}

/// How firmly `holding` holds, for telling the worst of a model's
/// pieces: loose first, then the earlier freed, then one place.
fn rank(holding: &Holding) -> (u8, f64) {
    let held_mm: f64 = holding.held.iter().map(|(from, to)| to - from).sum();
    match holding.verdict {
        Held::Loose => (0, 0.0),
        Held::OnePlace => (1, held_mm),
        Held::Places(_) => (2, held_mm),
        Held::AllRound => (3, held_mm),
    }
}

/// The error for a stock that has no bottom side's view: validation
/// reports each first.
pub(crate) fn no_view(reason: SideError) -> CamError {
    match reason {
        SideError::NoThickness => CamError::MissingThickness,
        SideError::OneSided | SideError::StockSize => {
            CamError::internal("a stock that cannot be turned over was asked how it holds a part")
        }
    }
}

/// One piece of a model's outline as [`holding`] asks it.
struct PartAsked {
    /// The points asked round its outer edge.
    asked: Vec<Asked>,
    /// The cell of standing stock beside each; `None` where there is
    /// none, which holds nothing.
    cells: Vec<Option<usize>>,
    /// After which operation, as its place in cut order, each point is
    /// first not held; the number of them while it always is.
    freed: Vec<usize>,
}

/// How one piece of `instance`'s outline is held, from when each of
/// its points is first not held.
fn held_part(
    instance: &FeatureInstance,
    kind: &Part,
    part: &PartAsked,
    cuts: &[Cutting],
) -> Holding {
    let count = cuts.len();
    let perimeter_mm: f64 = part.asked.iter().map(|at| at.piece_mm).sum();
    let stretches = |after: usize| {
        let held: Vec<bool> = part.freed.iter().map(|k| *k > after).collect();
        stretches_of(&part.asked, &held)
    };
    let freed_by = (0..count)
        .find(|k| stretches(*k).is_empty())
        .and_then(|k| cuts.get(k))
        .map(|cut| cut.op.clone());
    let held = stretches(count.saturating_sub(1));
    let all_round = !part.asked.is_empty() && part.freed.iter().all(|k| *k >= count);
    let places = places_of(&held, perimeter_mm);
    let verdict = match places.as_slice() {
        [] => Held::Loose,
        _ if all_round => Held::AllRound,
        [(from, to)] if to - from < ONE_PLACE_SHARE * perimeter_mm => Held::OnePlace,
        several => Held::Places(several.len()),
    };
    Holding {
        instance: instance.id.clone(),
        name: instance.name.clone(),
        perimeter_mm,
        held,
        verdict,
        freed_by,
        part: kind.clone(),
    }
}

/// The stock seen from above as square cells, and what stands of each
/// after the operations cut so far: one span from the highest any
/// bottom side operation cuts it up to, to the lowest any top side one
/// cuts it down to (each side cuts from its own face, so what is left
/// of a column is one span).
struct Grid {
    cell_mm: f64,
    columns: usize,
    rows: usize,
    thickness_mm: f64,
    /// Whether the cell's centre is in a model's outline: the part, and
    /// never standing stock.
    in_model: Vec<bool>,
    /// Every model's outline.
    models: Option<kept::Outline>,
    /// What stands of each cell: from, to, mm above the stock bottom.
    spans: Vec<(f64, f64)>,
    /// Whether any operation so far may cut the cell at all.
    touched: Vec<bool>,
}

impl Grid {
    /// The uncut stock, `width_mm` × `height_mm` × `thickness_mm`, in
    /// cells of [`CELL_MM`] (larger on a stock that would have more than
    /// [`MOST_CELLS`]), with the cells in `models` marked.
    fn of(width_mm: f64, height_mm: f64, thickness_mm: f64, models: Option<kept::Outline>) -> Self {
        #[allow(clippy::cast_precision_loss, reason = "a constant under 2^53")]
        let most = MOST_CELLS as f64;
        let cell_mm = CELL_MM.max((width_mm * height_mm).max(0.0).sqrt() / most.sqrt());
        let count = |extent_mm: f64| {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a whole number from 1 to MOST_CELLS"
            )]
            let cells = (extent_mm / cell_mm).ceil().clamp(1.0, most) as usize;
            cells
        };
        let (columns, rows) = (count(width_mm), count(height_mm));
        let cells = columns * rows;
        let mut grid = Self {
            cell_mm,
            columns,
            rows,
            thickness_mm,
            in_model: vec![false; cells],
            models: None,
            spans: vec![(0.0, thickness_mm); cells],
            touched: vec![false; cells],
        };
        if let Some(models) = &models {
            for index in 0..cells {
                let centre = grid.centre(index);
                // A cell within a hair of the outline is the model's:
                // what is asked of it there is the model's own height.
                let near = models
                    .edge_distance_mm(centre)
                    .is_some_and(|d_mm| d_mm <= FIRST_COLUMN_MM);
                if let Some(cell) = grid.in_model.get_mut(index) {
                    *cell = near || models.contains(centre);
                }
            }
        }
        grid.models = models;
        grid
    }

    /// The centre of cell `index`.
    fn centre(&self, index: usize) -> Point {
        let (column, row) = (index % self.columns.max(1), index / self.columns.max(1));
        #[allow(clippy::cast_precision_loss, reason = "under MOST_CELLS")]
        let (x, y) = (column as f64, row as f64);
        Point::new((x + 0.5) * self.cell_mm, (y + 0.5) * self.cell_mm)
    }

    /// The cell `p` is in; `None` off the stock.
    fn index_at(&self, p: Point) -> Option<usize> {
        let (x, y) = (p.x / self.cell_mm, p.y / self.cell_mm);
        if x.is_nan() || y.is_nan() || x < 0.0 || y < 0.0 {
            return None;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "positive, and held to the grid below"
        )]
        let (column, row) = (x.floor().min(1e9) as usize, y.floor().min(1e9) as usize);
        (column < self.columns && row < self.rows).then_some(row * self.columns + column)
    }

    /// The cells from `from_mm` to `to_mm` along an axis of `count`.
    fn range(&self, from_mm: f64, to_mm: f64, count: usize) -> Option<(usize, usize)> {
        let last = count.checked_sub(1)?;
        let (from, to) = (
            (from_mm / self.cell_mm).floor(),
            (to_mm / self.cell_mm).floor(),
        );
        if from.is_nan() || to.is_nan() || to < 0.0 {
            return None;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "held to the grid"
        )]
        let (from, to) = (from.clamp(0.0, 1e9) as usize, to.min(1e9) as usize);
        (from <= last).then_some((from, to.min(last)))
    }

    /// The cell of standing stock beside the point `at` of an outline:
    /// the first, outward from just off it, whose centre is in no model;
    /// `None` off the stock, or where there is none within a cell and a
    /// half.
    fn beside(&self, at: &Asked) -> Option<usize> {
        let mut out_mm = FIRST_COLUMN_MM;
        while out_mm <= FIRST_COLUMN_MM + 1.5 * self.cell_mm {
            let q = Point::new(
                at.on.x + at.outward.x * out_mm,
                at.on.y + at.outward.y * out_mm,
            );
            let index = self.index_at(q)?;
            if !self.in_model.get(index).copied().unwrap_or(true) {
                return Some(index);
            }
            out_mm += self.cell_mm / 4.0;
        }
        None
    }

    /// Cuts `cut` into the cells it may reach: each to the lowest it
    /// may leave anywhere in the cell.
    fn cut(&mut self, cut: &Cutting, turn: &Turn) {
        let Some(area) = cut.area(turn) else {
            return;
        };
        let (Some((c0, c1)), Some((r0, r1))) = (
            self.range(area.min.x, area.max.x, self.columns),
            self.range(area.min.y, area.max.y, self.rows),
        ) else {
            return;
        };
        let half_mm = self.cell_mm / 2.0;
        for row in r0..=r1 {
            for column in c0..=c1 {
                let index = row * self.columns + column;
                if self.in_model.get(index).copied().unwrap_or(true) {
                    continue;
                }
                let in_model = |q: Point| self.models.as_ref().is_some_and(|m| m.contains(q));
                let Some(left_mm) = cut.left_at(self.centre(index), half_mm, turn, &in_model)
                else {
                    continue;
                };
                if let Some(touched) = self.touched.get_mut(index) {
                    *touched = true;
                }
                if let Some(span) = self.spans.get_mut(index) {
                    match cut.face {
                        Face::Top => span.1 = span.1.min(left_mm),
                        Face::Bottom => span.0 = span.0.max(self.thickness_mm - left_mm),
                    }
                }
            }
        }
    }

    /// Which cells are joined to the stock's remainder: the cells along
    /// its outer border that no operation cuts, which the stock is held
    /// by.
    fn reached(&self) -> Vec<bool> {
        let (columns, rows) = (self.columns, self.rows);
        let seeds: Vec<bool> = (0..self.spans.len())
            .map(|index| {
                let (column, row) = (index % columns, index / columns);
                let border = column == 0 || row == 0 || column + 1 == columns || row + 1 == rows;
                border && !self.touched.get(index).copied().unwrap_or(true)
            })
            .collect();
        let standing: Vec<bool> = self.in_model.iter().map(|m| !m).collect();
        reached_from(columns, &self.spans, &standing, &seeds)
    }
}

/// Which of a grid of cells `columns` wide are joined to a seed: from
/// each `seeds` cell, across the sides of cells, through cells that are
/// `standing` and keep [`FREE_SKIN_MM`] of `spans` (from, to), each
/// sharing that much height with the cell before it.
pub(super) fn reached_from(
    columns: usize,
    spans: &[(f64, f64)],
    standing: &[bool],
    seeds: &[bool],
) -> Vec<bool> {
    let count = spans.len();
    let mut reached = vec![false; count];
    if columns == 0 {
        return reached;
    }
    // Not a number is no web.
    let thick = |index: usize| {
        standing.get(index).copied().unwrap_or(false)
            && spans
                .get(index)
                .is_some_and(|(from, to)| to - from >= FREE_SKIN_MM)
    };
    let mut queue: Vec<usize> = (0..count)
        .filter(|index| seeds.get(*index).copied().unwrap_or(false) && thick(*index))
        .collect();
    for index in &queue {
        if let Some(cell) = reached.get_mut(*index) {
            *cell = true;
        }
    }
    while let Some(index) = queue.pop() {
        let Some(&(from, to)) = spans.get(index) else {
            continue;
        };
        let column = index % columns;
        let neighbours = [
            (column > 0).then(|| index - 1),
            (column + 1 < columns).then(|| index + 1),
            index.checked_sub(columns),
            Some(index + columns).filter(|i| *i < count),
        ];
        for next in neighbours.into_iter().flatten() {
            if reached.get(next).copied().unwrap_or(true) || !thick(next) {
                continue;
            }
            let Some(&(next_from, next_to)) = spans.get(next) else {
                continue;
            };
            if to.min(next_to) - from.max(next_from) >= FREE_SKIN_MM {
                if let Some(cell) = reached.get_mut(next) {
                    *cell = true;
                }
                queue.push(next);
            }
        }
    }
    reached
}

/// An enabled operation as [`holding`] reads it.
struct Cutting {
    op: OperationId,
    /// The side it cuts from.
    face: Face,
    cut: Cut,
}

/// What an operation may cut.
enum Cut {
    /// A surface operation, in its side's view.
    Surface {
        surface: Box<Surface>,
        /// Whether it is a Surface Rough.
        rough: bool,
        /// Where its cutter's centre may be; `None` when nowhere.
        reach: Option<kept::Outline>,
    },
    /// Any other: what it may sweep, in project space.
    Swept(Swept),
}

/// What an operation other than a surface one may cut, seen from
/// above, in project space: everything within `reach_mm` of its
/// targets' paths, and, for a kind that clears inside them, everything
/// inside their closed ones; down to one height, but where a tab of a
/// Profile's own stands.
struct Swept {
    /// Every path, for its distance; `None` for none.
    paths: Option<kept::Outline>,
    /// The closed paths it clears inside; `None` for a kind that cuts
    /// along its paths only.
    inside: Option<kept::Outline>,
    reach_mm: f64,
    /// The box round everything it may cut.
    area: Option<Rect>,
    /// The height it cuts to in its view, mm above the bed; below 0 for
    /// a cut through.
    cut_z_mm: f64,
    /// A Profile's placed tabs it rises over.
    tabs: Vec<ProfileTab>,
}

/// How far below the bed a cut taken to go through is, mm.
const THROUGH_MM: f64 = 1.0;

impl Swept {
    /// What sweeps `paths`, those and their inside when `inside`, within
    /// `reach_mm`, to `cut_z_mm`.
    fn of(paths: &[Polyline], inside: bool, reach_mm: f64, cut_z_mm: f64) -> Self {
        // Past the reach by more than any cell's half diagonal.
        let index_mm = reach_mm + 4.0;
        let area = paths
            .iter()
            .filter_map(Polyline::bounds)
            .reduce(|a, b| a.including(b.min).including(b.max))
            .map(|r| grow(r, index_mm));
        let closed: Vec<Polyline> = paths.iter().filter(|p| p.is_closed()).cloned().collect();
        Self {
            paths: kept::Outline::of_paths(paths, index_mm),
            inside: if inside {
                kept::Outline::of_paths(&closed, 0.0)
            } else {
                None
            },
            reach_mm,
            area,
            cut_z_mm,
            tabs: Vec::new(),
        }
    }

    /// The lowest it leaves the cell round `p`, `half_mm` either way, in
    /// its view; `None` where it cuts none of it.
    fn left_at(&self, p: Point, half_mm: f64) -> Option<f64> {
        let area = self.area?;
        if !in_rect(grow(area, half_mm), p) {
            return None;
        }
        // Every point of the cell is within its half diagonal of `p`.
        let margin_mm = half_mm * std::f64::consts::SQRT_2;
        let near = self
            .paths
            .as_ref()
            .and_then(|paths| paths.edge_distance_mm(p))
            .is_some_and(|d_mm| d_mm <= self.reach_mm + margin_mm);
        let inside = self
            .inside
            .as_ref()
            .is_some_and(|inside| inside.contains(p));
        if !(near || inside) {
            return None;
        }
        let tab_mm = self
            .tabs
            .iter()
            .filter_map(|tab| tab.top_near(p, self.reach_mm + margin_mm, margin_mm, self.cut_z_mm))
            .fold(f64::NEG_INFINITY, f64::max);
        Some(self.cut_z_mm.max(tab_mm))
    }
}

/// `rect` grown by `by_mm` all round.
fn grow(rect: Rect, by_mm: f64) -> Rect {
    Rect {
        min: Point::new(rect.min.x - by_mm, rect.min.y - by_mm),
        max: Point::new(rect.max.x + by_mm, rect.max.y + by_mm),
    }
}

/// A placed tab a Profile rises over.
struct ProfileTab {
    /// The outline it is on, placed in project space.
    outline: Polyline,
    /// Where along that outline it is centred, mm.
    at_mm: f64,
    width_mm: f64,
    /// Its top in its Profile's view, mm above the bed.
    top_z_mm: f64,
    shape: TabShape,
}

impl ProfileTab {
    /// The tab's top over the whole of a cell round `p`, in its
    /// Profile's view: `p` within `gap_mm` of the tab's outline, and
    /// the stretch of it within `margin_mm` of the point nearest `p`
    /// all under the tab; `None` otherwise. A square tab is its top
    /// along its width; a smooth one is a ramp from the cut's floor at
    /// each end of its width up to its top at the middle, taken at the
    /// cell's lower end.
    fn top_near(&self, p: Point, gap_mm: f64, margin_mm: f64, cut_z_mm: f64) -> Option<f64> {
        let near = nearest_point(&self.outline, p)?;
        if near.gap_mm > gap_mm {
            return None;
        }
        let length_mm = self.outline.length_mm();
        let apart_mm = (near.along_mm - self.at_mm).abs();
        let apart_mm = if self.outline.is_closed() && length_mm > 0.0 {
            apart_mm.min(length_mm - apart_mm)
        } else {
            apart_mm
        } + margin_mm;
        let half_mm = self.width_mm / 2.0;
        if !(half_mm > 0.0 && apart_mm <= half_mm) {
            return None;
        }
        Some(match self.shape {
            TabShape::Rect => self.top_z_mm,
            TabShape::Smooth => cut_z_mm + (self.top_z_mm - cut_z_mm) * (1.0 - apart_mm / half_mm),
        })
    }
}

impl Cutting {
    /// `operation` of `view`, the view of `project` with `face` up, as
    /// what it may cut.
    fn of(
        project: &Project,
        view: &Project,
        face: Face,
        operation: &Operation,
        thickness_mm: f64,
    ) -> Result<Self, CamError> {
        let id = operation.id();
        // Each depth resolved as the operation's generator resolves it
        // (S32), in its side's view, whose stock is the project's.
        let depth = |set: Option<Depth>, allowance_mm: f64| {
            cut_depth_mm(id, set, view, allowance_mm).map(|d_mm| thickness_mm - d_mm)
        };
        let diameter = |tool: &ToolId| -> Result<f64, CamError> {
            let tool = tool_of(view, id, tool)?;
            check_diameter(tool)?;
            Ok(tool.diameter_mm)
        };
        let through = -THROUGH_MM;
        let paths = |targets: &[InstanceId]| placed_paths(project, id, targets);
        let cut = match operation {
            Operation::SurfaceRough(op) => Self::surface(Surface::of_rough(view, op)?, true),
            Operation::SurfaceFinish(op) => Self::surface(Surface::of_finish(view, op)?, false),
            Operation::Profile(op) => {
                // Its kerf either side of the outline, and a lead's arc
                // and overcut beyond it.
                let lead_mm = op.lead.as_ref().map_or(0.0, |lead| {
                    2.0 * lead.radius_mm.abs() + lead.overcut_mm.abs()
                });
                let mut swept = Swept::of(
                    &paths(&op.targets)?,
                    false,
                    diameter(&op.tool)? + lead_mm,
                    depth(op.depth, op.through_cut_allowance_mm)?,
                );
                swept.tabs = profile_tabs(project, view, op, swept.cut_z_mm)?;
                Cut::Swept(swept)
            }
            Operation::Pocket(op) => {
                diameter(&op.tool)?;
                Cut::Swept(Swept::of(
                    &paths(&op.targets)?,
                    true,
                    0.0,
                    depth(op.depth, op.through_cut_allowance_mm)?,
                ))
            }
            Operation::Drill(op) => {
                // A plunge of the tool at each target's middle.
                let radius_mm = diameter(&op.tool)? / 2.0;
                let discs: Vec<Polyline> = paths(&op.targets)?
                    .iter()
                    .filter_map(Polyline::bounds)
                    .map(|b| {
                        let middle =
                            Point::new((b.min.x + b.max.x) / 2.0, (b.min.y + b.max.y) / 2.0);
                        Polyline::circle(middle, radius_mm)
                    })
                    .collect();
                Cut::Swept(Swept::of(
                    &discs,
                    true,
                    0.0,
                    depth(op.depth, op.through_cut_allowance_mm)?,
                ))
            }
            Operation::Bore(op) => {
                diameter(&op.tool)?;
                Cut::Swept(Swept::of(
                    &paths(&op.targets)?,
                    true,
                    0.0,
                    depth(op.depth, op.through_cut_allowance_mm)?,
                ))
            }
            Operation::Engrave(op) => Cut::Swept(Swept::of(
                &paths(&op.targets)?,
                false,
                diameter(&op.tool)? / 2.0,
                depth(op.depth, op.through_cut_allowance_mm)?,
            )),
            // How deep a V-bit goes is the carving's: taken through.
            Operation::VCarve(op) => Cut::Swept(Swept::of(
                &paths(&op.targets)?,
                true,
                diameter(&op.tool)? / 2.0,
                through,
            )),
            Operation::Inlay(op) => {
                let mut all = paths(&op.targets)?;
                all.extend(paths(&op.boundary)?);
                Cut::Swept(Swept::of(
                    &all,
                    true,
                    diameter(&op.tool)? + op.margin_mm.unwrap_or(0.0).abs(),
                    through,
                ))
            }
            Operation::PhotoVCarve(op) => {
                // The picture's rectangle; the whole stock when it is
                // not found.
                let rect = project
                    .bitmaps
                    .iter()
                    .find(|b| b.id == op.image)
                    .map_or_else(
                        || {
                            Polyline::rect(
                                Point::new(0.0, 0.0),
                                project.stock.width_mm,
                                project.stock.height_mm,
                            )
                        },
                        |b| Polyline::rect(Point::new(b.x_mm, b.y_mm), b.width_mm, b.height_mm),
                    );
                Cut::Swept(Swept::of(&[rect], true, diameter(&op.tool)? / 2.0, through))
            }
        };
        Ok(Self {
            op: id.clone(),
            face,
            cut,
        })
    }

    fn surface(surface: Surface, rough: bool) -> Cut {
        Cut::Surface {
            rough,
            reach: surface.cutter_reach(),
            surface: Box::new(surface),
        }
    }

    /// The box round everything it may cut, in project space.
    fn area(&self, turn: &Turn) -> Option<Rect> {
        match &self.cut {
            Cut::Surface { surface, .. } => {
                let by_mm = surface.tip.radius_mm().max(ROUGH_PAST_MM) + 1.0;
                let area = grow(surface.area, by_mm);
                Some(match self.face {
                    Face::Top => area,
                    Face::Bottom => {
                        let (a, b) = (turn.point(area.min), turn.point(area.max));
                        Rect::from_point(a).including(b)
                    }
                })
            }
            Cut::Swept(swept) => swept.area,
        }
    }

    /// The lowest it leaves the cell round the project's point `p`,
    /// `half_mm` either way, in its view; `None` where it cuts none of
    /// it. A corner of the cell `in_model`, or in a surface operation's
    /// own outline of its models, is the part, not stock, and is not
    /// asked of a surface operation; its middle always is.
    fn left_at(
        &self,
        p: Point,
        half_mm: f64,
        turn: &Turn,
        in_model: &dyn Fn(Point) -> bool,
    ) -> Option<f64> {
        match &self.cut {
            Cut::Surface {
                surface,
                rough,
                reach,
            } => {
                let reach = reach.as_ref()?;
                // Its middle and its corners: the lowest any is cut to.
                [
                    (0.0, 0.0),
                    (-1.0, -1.0),
                    (1.0, -1.0),
                    (-1.0, 1.0),
                    (1.0, 1.0),
                ]
                .iter()
                .map(|(dx, dy)| Point::new(p.x + dx * half_mm, p.y + dy * half_mm))
                .enumerate()
                .filter(|(k, q)| *k == 0 || !in_model(*q))
                .filter_map(|(k, q)| {
                    let seen = match self.face {
                        Face::Top => q,
                        Face::Bottom => turn.point(q),
                    };
                    // A corner in the operation's own outline of its
                    // models is over the part.
                    if k > 0 && surface.outline.iter().any(|part| part.contains_point(seen)) {
                        return None;
                    }
                    surface.column_stands(reach, *rough, seen)
                })
                .reduce(f64::min)
            }
            Cut::Swept(swept) => swept.left_at(p, half_mm),
        }
    }
}

/// The placed paths of `targets`, project space.
fn placed_paths(
    project: &Project,
    op: &OperationId,
    targets: &[InstanceId],
) -> Result<Vec<Polyline>, CamError> {
    target_profiles(project, op, targets)
        .map(|profile| profile?.placed())
        .collect()
}

/// The placed tabs of `view`, the view of `face`, that its Profile `op`
/// rises over above `cut_z_mm`, each where its instance puts it in
/// project space, which is the same place of the stock from either side.
/// They are the view's: the Profile tabs of that side, and every drawn
/// shape's two-sided tab at its top face as that side sees it
/// (`Project::on_side`; twins-and-through capability 233), so a drawn
/// shape's tab is counted for both sides.
fn profile_tabs(
    project: &Project,
    view: &Project,
    op: &ProfileOp,
    cut_z_mm: f64,
) -> Result<Vec<ProfileTab>, CamError> {
    let crossed = crate::placed_tabs::crossed_by(view, op)?;
    Ok(view
        .tabs
        .iter()
        .filter(|tab| crossed.contains(&tab.id))
        .filter(|tab| tab.height_mm > cut_z_mm)
        .filter_map(|tab| {
            let instance = project.instances.iter().find(|i| i.id == tab.instance)?;
            let drawn = project
                .definitions
                .get(&instance.definition)?
                .profiles
                .get(tab.profile)?;
            let outline = instance.transform.apply_polyline(drawn).ok()?;
            let at = instance.transform.apply(Point::new(tab.x_mm, tab.y_mm));
            let at_mm = nearest_point(&outline, at)?.along_mm;
            Some(ProfileTab {
                outline,
                at_mm,
                width_mm: tab.width_mm,
                top_z_mm: tab.height_mm,
                shape: tab.shape,
            })
        })
        .collect())
}

/// True when `p` is in `rect`, its edges included.
fn in_rect(rect: Rect, p: Point) -> bool {
    p.x >= rect.min.x && p.x <= rect.max.x && p.y >= rect.min.y && p.y <= rect.max.y
}

/// The places `stretches` hold an outline `perimeter_mm` long at:
/// stretches nearer each other than [`HOLD_LEAST_MM`] along the outline
/// are one place, from the start of the first to the end of the last,
/// since a part swings on two tabs side by side as on one.
fn places_of(stretches: &[(f64, f64)], perimeter_mm: f64) -> Vec<(f64, f64)> {
    let mut places: Vec<(f64, f64)> = Vec::new();
    for &(from_mm, to_mm) in stretches {
        match places.last_mut() {
            Some(last) if from_mm - last.1 < HOLD_LEAST_MM => last.1 = last.1.max(to_mm),
            _ => places.push((from_mm, to_mm)),
        }
    }
    // Round the outline's start: the last place and the first.
    if let [first, .., last] = places.as_slice()
        && first.0 + perimeter_mm - last.1 < HOLD_LEAST_MM
    {
        let joined = (last.0, first.1 + perimeter_mm);
        places.pop();
        if let Some(first) = places.first_mut() {
            *first = joined;
        }
    }
    places
}

/// The stretches of `held` points round the outline `asked` walks, each
/// [`HOLD_LEAST_MM`] long or more, as where it starts and ends, mm along
/// the outline; a stretch through the outline's start is one stretch,
/// and ends past the outline's length. Every point held is one stretch,
/// the whole outline.
fn stretches_of(asked: &[Asked], held: &[bool]) -> Vec<(f64, f64)> {
    let count = asked.len().min(held.len());
    if count == 0 {
        return Vec::new();
    }
    let perimeter_mm: f64 = asked.iter().map(|at| at.piece_mm).sum();
    let is_held = |index: usize| held.get(index % count).copied().unwrap_or(false);
    // Start after a point that is not held, so no stretch is split.
    let Some(gap) = (0..count).find(|index| !is_held(*index)) else {
        return vec![(0.0, perimeter_mm)];
    };
    let mut stretches = Vec::new();
    let mut run: Option<(f64, f64)> = None;
    for offset in 1..=count {
        let index = (gap + offset) % count;
        let Some(at) = asked.get(index) else {
            continue;
        };
        if is_held(index) {
            run = Some(match run {
                None => (at.from_mm, at.piece_mm),
                Some((from_mm, length_mm)) => (from_mm, length_mm + at.piece_mm),
            });
        } else if let Some((from_mm, length_mm)) = run.take()
            && length_mm >= HOLD_LEAST_MM
        {
            stretches.push((from_mm, from_mm + length_mm));
        }
    }
    stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
    stretches
}
