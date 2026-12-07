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
//! [`holding`] says, for a project cut from two sides, how each model
//! that operations of *both* sides cut round is joined to the standing
//! stock once they are all cut, and which operation frees it when
//! nothing does (two-sided functional spec, capability 164; design
//! addendum, "The part is never left loose"). It is worked out from the
//! project alone, from what each operation may cut, and reads no
//! simulation (S22). A model that nothing holds is
//! [`CamError::PartLoose`], which stops every export; a model held in
//! one short place is the warning `part_on_one_tab`.
//!
//! **What is asked.** Round the outer edge of each piece of the model's
//! outline, every [`ASK_EVERY_MM`] or less, a line of **columns** of
//! stock is walked outward from the outline, [`ASK_EVERY_MM`] apart, as
//! far as any of the operations reaches and one column more. Each
//! operation that names the model says how high (from the top) or how
//! low (from the bottom) it leaves each column:
//!
//! - a surface operation, in its own side's view: nothing where no
//!   part of its cutter can be over the column; a tab's top where the
//!   column is in a tab's own material (a model tab's bar, or a
//!   Profile tab's stretch of kerf); else the lowest its tip may be
//!   near there, which is its floor, or beside the models *to the
//!   model's edge* the edge line less *Past the edge line* (with what a
//!   rough leaves above);
//! - a Profile: its depth within its tool's diameter of the outline,
//!   whichever side of the outline it cuts on, and where one of its own
//!   side's tabs that it rises over spans the point of the outline, the
//!   tab's top (a smooth tab's at that point of its ramp);
//! - a Pocket: its depth anywhere in the box round its targets.
//!
//! The **web** of a column after an operation is what is left between
//! the lowest any top-side operation so far cuts it to and the highest
//! any bottom-side one cuts it up to.
//!
//! **Held** at a point of the outline, after an operation, when along
//! the line every column out to the first one past everything cut is on
//! the stock and keeps a web of [`FREE_SKIN_MM`], each column's web
//! shares that much height with the next one's, and the line does not
//! come to a model (the model's own outline again, or another model's)
//! as far as any of the operations' areas reach. Where a model tab's bar
//! stands at the point the line may also be walked the way the bar
//! runs. A stretch of held points [`HOLD_LEAST_MM`] long or more holds
//! the model; shorter stretches hold nothing.
//!
//! **Where it errs, it errs towards loose.** A fin or a fillet a ball
//! leaves beside the edge line is never counted: only what no tip may
//! cut is. A Profile is taken to cut round the model whichever side of
//! the outline it is on, and a Pocket to clear its targets' whole box.
//! A tab between two models holds neither. What it does not see: a cut
//! by an operation that does not name the model (design addendum, open
//! question 8).

use super::boundary::{self, BOUNDARY_TOLERANCE_MM};
use super::{DOMAIN_REACH_MM, Surface, kept};
use crate::context::{check_diameter, cut_depth_mm, thickness_mm, tool_of};
use crate::error::CamError;
use crate::targets::target_profiles;
use crate::warning::Warning;
use dc_geometry::{Point, Polyline, Rect, Region, Vec2, area_mm2, intersection, nearest_point};
use dc_project::{
    Face, InstanceId, Operation, OperationId, PocketOp, ProfileOp, Project, SideError, TabShape,
    Turn,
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

/// How far outside the outline the first column of stock is asked, mm:
/// past the thousandth of a millimetre the outline's booleans keep.
const FIRST_COLUMN_MM: f64 = 0.05;

/// How much nearer than its radius a cutter is taken to come to a
/// column it does not reach, mm.
const REACH_SLACK_MM: f64 = 0.05;

/// How far past its domain a Surface Rough is taken to clear, mm: more
/// than a level's section passes it by.
const ROUGH_PAST_MM: f64 = 0.5;

/// How far from the model's outline a Profile's tab may be found to be
/// on it, mm.
const ON_OUTLINE_MM: f64 = 0.05;

/// The most columns walked along one line: 10 m of stock.
const MOST_COLUMNS: usize = 20_000;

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

/// How each model of `project` that enabled operations of both sides cut
/// round is held after each of them, in the instances' order, from the
/// project alone (module docs; S29, S22). None for a project cut from
/// one side, and none for a model only one side cuts round, which is
/// `surface_frees_model`'s.
///
/// # Errors
///
/// What stops an operation that cuts round a model from being read: as
/// [`Surface::of_rough`] and [`Surface::of_finish`] for a surface
/// operation, as [`crate::generate_profile`] for a Profile's tool,
/// targets and depth, and [`CamError::MissingDepth`] for a Pocket. A
/// caller that writes programs refuses on any of them: what cannot be
/// read is not known to hold.
pub fn holding(project: &Project) -> Result<Vec<Holding>, CamError> {
    if !project.stock.sides.is_two() {
        return Ok(Vec::new());
    }
    let thickness_mm = thickness_mm(project)?;
    let turn = Turn::of(project).map_err(no_view)?;
    // Cut order: the top's operations in list order, then the bottom's.
    let mut cuts = Vec::new();
    for face in [Face::Top, Face::Bottom] {
        let view = project.on_side(face).map_err(no_view)?;
        for operation in view.operations.iter().filter(|o| o.enabled()) {
            if let Some(cut) = Cutting::of(project, &view, face, operation, thickness_mm)? {
                cuts.push(cut);
            }
        }
    }
    let Some(first) = cuts.first() else {
        return Ok(Vec::new());
    };
    let is_model = |definition| {
        project
            .definitions
            .get(definition)
            .is_some_and(|d| d.model.is_some())
    };
    // Every model's outline: a line of columns that comes to one has
    // come to no standing stock.
    let mut every = Vec::new();
    for instance in project.instances.iter().filter(|i| is_model(&i.definition)) {
        every.extend(boundary::model_outline(project, &first.op, &instance.id)?);
    }
    let models = kept::Outline::of(&every, DOMAIN_REACH_MM);
    let stock = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(project.stock.width_mm, project.stock.height_mm),
    };
    let mut all = Vec::new();
    for instance in project.instances.iter().filter(|i| is_model(&i.definition)) {
        let mine: Vec<&Cutting> = cuts
            .iter()
            .filter(|cut| cut.targets.contains(&instance.id))
            .collect();
        let both = [Face::Top, Face::Bottom]
            .iter()
            .all(|face| mine.iter().any(|cut| cut.face == *face));
        if !both {
            continue;
        }
        let parts = boundary::model_outline(project, &first.op, &instance.id)?;
        let asking = Asking {
            instance: &instance.id,
            mine: &mine,
            models: models.as_ref(),
            edges: kept::Outline::of(&parts, kerf_reach_mm(&mine)),
            stock,
            turn: &turn,
            thickness_mm,
        };
        // The piece of the outline held least says how the model is held.
        let mut worst: Option<Holding> = None;
        for part in &parts {
            let found = asking.part(part, &instance.name);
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
            freed_by: mine.last().map(|cut| cut.op.clone()),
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
fn no_view(reason: SideError) -> CamError {
    match reason {
        SideError::NoThickness => CamError::MissingThickness,
        SideError::OneSided | SideError::StockSize => {
            CamError::internal("a stock that cannot be turned over was asked how it holds a part")
        }
    }
}

/// How far from the outline its edges are indexed, mm: past the widest
/// Profile's kerf.
fn kerf_reach_mm(mine: &[&Cutting]) -> f64 {
    mine.iter()
        .filter_map(|cut| match &cut.cut {
            Cut::Profile { kerf_mm, .. } => Some(*kerf_mm),
            Cut::Surface { .. } | Cut::Pocket { .. } => None,
        })
        .fold(0.0, f64::max)
        + 1.0
}

/// An enabled operation that cuts round models, as [`holding`] reads it.
struct Cutting {
    op: OperationId,
    /// The side it cuts from.
    face: Face,
    /// The instances it names.
    targets: Vec<InstanceId>,
    cut: Cut,
}

/// What an operation cuts round a model.
enum Cut {
    /// A surface operation, in its side's view.
    Surface {
        surface: Box<Surface>,
        /// Whether it is a Surface Rough.
        rough: bool,
        /// Where its cutter's centre may be; `None` when nowhere.
        reach: Option<kept::Outline>,
    },
    /// A Profile: its kerf's width from the outline, the height it cuts
    /// to in its view, and its tabs, in project space.
    Profile {
        kerf_mm: f64,
        cut_z_mm: f64,
        tabs: Vec<ProfileTab>,
    },
    /// A Pocket: the box round its targets, in project space, and the
    /// height it cuts to in its view.
    Pocket { area: Option<Rect>, cut_z_mm: f64 },
}

/// A placed tab a Profile rises over.
struct ProfileTab {
    instance: InstanceId,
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
    /// The tab's top at the point `on` of the outline, in its Profile's
    /// view; `None` where it does not span the point. A square tab is
    /// its top along its width; a smooth one is a ramp from the cut's
    /// floor at each end of its width up to its top at the middle.
    fn top_at(&self, on: Point, cut_z_mm: f64) -> Option<f64> {
        let near = nearest_point(&self.outline, on)?;
        if near.gap_mm > ON_OUTLINE_MM {
            return None;
        }
        let length_mm = self.outline.length_mm();
        let apart_mm = (near.along_mm - self.at_mm).abs();
        let apart_mm = if self.outline.is_closed() && length_mm > 0.0 {
            apart_mm.min(length_mm - apart_mm)
        } else {
            apart_mm
        };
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
    /// what it cuts round its targets; `None` for a kind that cuts
    /// round nothing [`holding`] counts.
    fn of(
        project: &Project,
        view: &Project,
        face: Face,
        operation: &Operation,
        thickness_mm: f64,
    ) -> Result<Option<Self>, CamError> {
        let (targets, cut) = match operation {
            Operation::SurfaceRough(op) => (
                &op.targets,
                Self::surface(Surface::of_rough(view, op)?, true),
            ),
            Operation::SurfaceFinish(op) => (
                &op.targets,
                Self::surface(Surface::of_finish(view, op)?, false),
            ),
            Operation::Profile(op) => (
                &op.targets,
                Self::profile(project, view, face, op, thickness_mm)?,
            ),
            Operation::Pocket(op) => (&op.targets, Self::pocket(project, op, thickness_mm)?),
            _ => return Ok(None),
        };
        Ok(Some(Self {
            op: operation.id().clone(),
            face,
            targets: targets.clone(),
            cut,
        }))
    }

    fn surface(surface: Surface, rough: bool) -> Cut {
        Cut::Surface {
            rough,
            reach: surface.cutter_reach(),
            surface: Box::new(surface),
        }
    }

    fn profile(
        project: &Project,
        view: &Project,
        face: Face,
        op: &ProfileOp,
        thickness_mm: f64,
    ) -> Result<Cut, CamError> {
        let tool = tool_of(view, &op.id, &op.tool)?;
        check_diameter(tool)?;
        let depth_mm = cut_depth_mm(
            &op.id,
            op.depth_mm,
            thickness_mm,
            op.through_cut_allowance_mm,
        )?;
        let cut_z_mm = thickness_mm - depth_mm;
        // The tabs it rises over, as its own view has them; each where
        // its instance puts it in project space, which is the same
        // place of the stock from either side.
        let crossed = crate::placed_tabs::crossed_by(view, op)?;
        let tabs = project
            .tabs
            .iter()
            .filter(|tab| tab.face == face && crossed.contains(&tab.id))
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
                    instance: tab.instance.clone(),
                    outline,
                    at_mm,
                    width_mm: tab.width_mm,
                    top_z_mm: tab.height_mm,
                    shape: tab.shape,
                })
            })
            .collect();
        Ok(Cut::Profile {
            kerf_mm: tool.diameter_mm,
            cut_z_mm,
            tabs,
        })
    }

    fn pocket(project: &Project, op: &PocketOp, thickness_mm: f64) -> Result<Cut, CamError> {
        let depth_mm = cut_depth_mm(
            &op.id,
            op.depth_mm,
            thickness_mm,
            op.through_cut_allowance_mm,
        )?;
        let mut area: Option<Rect> = None;
        for profile in target_profiles(project, &op.id, &op.targets) {
            if let Some(bounds) = profile?.placed()?.bounds() {
                area = Some(match area {
                    None => bounds,
                    Some(a) => a.including(bounds.min).including(bounds.max),
                });
            }
        }
        Ok(Cut::Pocket {
            area,
            cut_z_mm: thickness_mm - depth_mm,
        })
    }
}

/// True when `p` is in `rect`, its edges included.
fn in_rect(rect: Rect, p: Point) -> bool {
    p.x >= rect.min.x && p.x <= rect.max.x && p.y >= rect.min.y && p.y <= rect.max.y
}

/// What [`holding`] asks of one model.
struct Asking<'a> {
    instance: &'a InstanceId,
    /// The operations that name it, in cut order.
    mine: &'a [&'a Cutting],
    /// Every model's outline.
    models: Option<&'a kept::Outline>,
    /// The model's own outline's edges, for a Profile's kerf.
    edges: Option<kept::Outline>,
    stock: Rect,
    turn: &'a Turn,
    thickness_mm: f64,
}

/// A column of stock on a line outward of the outline.
pub(super) struct Column {
    /// Whether it is on the stock.
    pub(super) on_stock: bool,
    /// Whether it is in a model's outline.
    pub(super) in_model: bool,
    /// The first operation, as its place in the model's, that cuts it;
    /// the number of them when none does.
    pub(super) first_cut: usize,
    /// The first operation, as its place in the model's, after which
    /// the column's web holds nothing; the number of them when it
    /// always holds.
    pub(super) thin_after: usize,
    /// What is left of it after each operation: from, to, mm above the
    /// stock bottom.
    pub(super) spans: Vec<(f64, f64)>,
}

impl Asking<'_> {
    /// The point of `face`'s view that the project's point `p` is.
    fn seen(&self, face: Face, p: Point) -> Point {
        match face {
            Face::Top => p,
            Face::Bottom => self.turn.point(p),
        }
    }

    /// How one piece of the model's outline is held.
    fn part(&self, part: &Region, name: &str) -> Holding {
        let asked = asked_round(part);
        let count = self.mine.len();
        // After which operation each point is first not held.
        let freed: Vec<usize> = asked.iter().map(|at| self.freed_after(at)).collect();
        let perimeter_mm: f64 = asked.iter().map(|at| at.piece_mm).sum();
        let stretches = |after: usize| {
            let held: Vec<bool> = freed.iter().map(|k| *k > after).collect();
            stretches_of(&asked, &held)
        };
        let freed_by = (0..count)
            .find(|k| stretches(*k).is_empty())
            .and_then(|k| self.mine.get(k))
            .map(|cut| cut.op.clone());
        let held = stretches(count.saturating_sub(1));
        let all_round = !asked.is_empty() && freed.iter().all(|k| *k >= count);
        let places = places_of(&held, perimeter_mm);
        let verdict = match places.as_slice() {
            [] => Held::Loose,
            _ if all_round => Held::AllRound,
            [(from, to)] if to - from < ONE_PLACE_SHARE * perimeter_mm => Held::OnePlace,
            several => Held::Places(several.len()),
        };
        Holding {
            instance: self.instance.clone(),
            name: name.to_owned(),
            perimeter_mm,
            held,
            verdict,
            freed_by,
        }
    }

    /// The first operation, as its place in the model's, after which
    /// the outline is not held at `at`; the number of them when it is
    /// held after every one.
    fn freed_after(&self, at: &Asked) -> usize {
        // Outward across the outline, and the way each model tab's bar
        // that stands at the point runs.
        let first = Point::new(
            at.on.x + at.outward.x * FIRST_COLUMN_MM,
            at.on.y + at.outward.y * FIRST_COLUMN_MM,
        );
        let mut ways = vec![at.outward];
        for cut in self.mine {
            let Cut::Surface { surface, .. } = &cut.cut else {
                continue;
            };
            let seen = self.seen(cut.face, first);
            for tab in &surface.tabs {
                let Some(out) = tab.outward() else {
                    continue;
                };
                if !tab.stands_at(seen) {
                    continue;
                }
                // A direction of the view, in project space.
                let tip = self.seen(cut.face, Point::new(seen.x + out.x, seen.y + out.y));
                let way = Vec2::new(tip.x - first.x, tip.y - first.y);
                if ways.iter().all(|w| (w.x - way.x).hypot(w.y - way.y) > 1e-6) {
                    ways.push(way);
                }
            }
        }
        ways.into_iter()
            .map(|way| self.freed_along(at, way))
            .max()
            .unwrap_or(0)
    }

    /// [`Asking::freed_after`], along the line of columns from the
    /// point `at` of the outline the way `way` goes.
    fn freed_along(&self, at: &Asked, way: Vec2) -> usize {
        let count = self.mine.len();
        // Where each Profile leaves the stock at this point of the
        // outline, in its view: the same for every column of its kerf.
        let at_outline: Vec<Option<f64>> = self
            .mine
            .iter()
            .map(|cut| match &cut.cut {
                Cut::Profile { cut_z_mm, tabs, .. } => Some(
                    tabs.iter()
                        .filter(|tab| &tab.instance == self.instance)
                        .filter_map(|tab| tab.top_at(at.on, *cut_z_mm))
                        .fold(*cut_z_mm, f64::max),
                ),
                Cut::Surface { .. } | Cut::Pocket { .. } => None,
            })
            .collect();
        let mut columns: Vec<Column> = Vec::new();
        // Whether the walk came to a column past everything cut, and
        // whether some surface operation does not cut the first column.
        let (mut ended, mut beside_uncut) = (false, false);
        for step in 0..MOST_COLUMNS {
            #[allow(clippy::cast_precision_loss, reason = "under 20 000")]
            let out_mm = FIRST_COLUMN_MM + ASK_EVERY_MM * step as f64;
            let q = Point::new(at.on.x + way.x * out_mm, at.on.y + way.y * out_mm);
            let mut within = false;
            let (mut top_mm, mut bottom_mm) = (self.thickness_mm, 0.0_f64);
            let mut column = Column {
                on_stock: in_rect(self.stock, q),
                in_model: self.models.is_some_and(|models| models.contains(q)),
                first_cut: count,
                thin_after: count,
                spans: Vec::with_capacity(count),
            };
            for (k, (cut, at_outline)) in self.mine.iter().zip(&at_outline).enumerate() {
                let seen = self.seen(cut.face, q);
                // The height the operation leaves the column at, in its
                // view; and whether the column is as far as it reaches.
                let left_mm = match &cut.cut {
                    Cut::Surface {
                        surface,
                        rough,
                        reach,
                    } => {
                        // Half a millimetre past its area no part of
                        // its cutter is over a column.
                        let area = surface.area;
                        within |= in_rect(
                            Rect {
                                min: Point::new(
                                    area.min.x - ASK_EVERY_MM,
                                    area.min.y - ASK_EVERY_MM,
                                ),
                                max: Point::new(
                                    area.max.x + ASK_EVERY_MM,
                                    area.max.y + ASK_EVERY_MM,
                                ),
                            },
                            seen,
                        );
                        reach
                            .as_ref()
                            .and_then(|reach| surface.column_stands(reach, *rough, seen))
                    }
                    Cut::Profile { kerf_mm, .. } => {
                        let in_kerf = self
                            .edges
                            .as_ref()
                            .and_then(|edges| edges.edge_distance_mm(q))
                            .is_some_and(|d_mm| d_mm <= *kerf_mm);
                        within |= in_kerf;
                        if in_kerf { *at_outline } else { None }
                    }
                    Cut::Pocket { area, cut_z_mm } => {
                        let inside = area.is_some_and(|area| in_rect(area, q));
                        within |= inside;
                        inside.then_some(*cut_z_mm)
                    }
                };
                if step == 0 && left_mm.is_none() && matches!(cut.cut, Cut::Surface { .. }) {
                    beside_uncut = true;
                }
                if let Some(left_mm) = left_mm {
                    column.first_cut = column.first_cut.min(k);
                    match cut.face {
                        Face::Top => top_mm = top_mm.min(left_mm),
                        Face::Bottom => bottom_mm = bottom_mm.max(self.thickness_mm - left_mm),
                    }
                }
                // Not a number is no web.
                let thin = !matches!(
                    (top_mm - bottom_mm).partial_cmp(&FREE_SKIN_MM),
                    Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
                );
                if thin && column.thin_after == count {
                    column.thin_after = k;
                }
                column.spans.push((bottom_mm, top_mm));
            }
            columns.push(column);
            if !within {
                // One column past everything any of them reaches.
                ended = true;
                break;
            }
        }
        if !ended {
            // The walk was stopped short of standing stock.
            return 0;
        }
        // Where a surface operation's cutter cannot come beside the
        // model (a notch narrower than it, a neighbour, a shape kept
        // out of), what stands there may stand on a model alone: then a
        // model anywhere on the way, as far as the operations' areas
        // reach, is no standing stock.
        if beside_uncut && columns.iter().any(|column| column.in_model) {
            return 0;
        }
        freed_of(&columns, count)
    }
}

/// The first of `count` operations, as its place in the model's, after
/// which the line of `columns` from a point of the outline out to the
/// first column past everything cut no longer joins the model to the
/// standing stock; `count` when it always does. After an operation, a
/// column is asked when it, or a column past the one before it, has been
/// cut, so that the line runs out to the first column past everything
/// cut so far; the first column is asked from the start. Every column
/// asked must be on the stock, in no model, keep a web of
/// [`FREE_SKIN_MM`], and share that much height with the next one.
pub(super) fn freed_of(columns: &[Column], count: usize) -> usize {
    // After which operation each column is first asked: when it, or
    // a column past the one before it, is first cut, so that it is
    // no farther out than the first column past everything cut so
    // far. The first column is asked from the start.
    let mut asked_after = vec![count; columns.len()];
    let mut cut_beyond = count;
    for (index, column) in columns.iter().enumerate().rev() {
        // Here `cut_beyond` is the first operation to cut a column
        // past this one.
        if let Some(next) = asked_after.get_mut(index + 1) {
            *next = cut_beyond.min(column.first_cut);
        }
        cut_beyond = cut_beyond.min(column.first_cut);
    }
    if let Some(first) = asked_after.first_mut() {
        *first = 0;
    }
    let mut freed = count;
    for (column, asked) in columns.iter().zip(&asked_after) {
        if *asked >= count {
            continue;
        }
        if !column.on_stock || column.in_model {
            freed = freed.min(*asked);
        }
        freed = freed.min(column.thin_after.max(*asked));
    }
    for (pair, asked) in columns.windows(2).zip(asked_after.iter().skip(1)) {
        let [near, far] = pair else {
            continue;
        };
        if *asked >= count {
            continue;
        }
        for (k, (a, b)) in near.spans.iter().zip(&far.spans).enumerate() {
            let shared_mm = a.1.min(b.1) - a.0.max(b.0);
            if shared_mm.is_nan() || shared_mm < FREE_SKIN_MM {
                freed = freed.min(k.max(*asked));
                break;
            }
        }
    }
    freed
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
