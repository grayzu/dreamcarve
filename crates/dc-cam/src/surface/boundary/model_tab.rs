// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's tab as a surface operation leaves it
//! (`docs/specs/phase-7/two-sided.md`, capability 163 and S29;
//! `docs/specs/phase-7/two-sided-design.md`, "Model tabs"). No upstream:
//! PureCutCNC has no two-sided machining.
//!
//! **The body, defined here and nowhere else.** A model's tab is a
//! straight bridge of stock from the model across the cut round it:
//!
//! - Its **stretch** is the part of its outline within half its width,
//!   along the outline, of the point of the outline nearest the tab's
//!   point.
//! - In plan it is a **bar**: as wide as the tab's width, centred on the
//!   middle of the stretch's chord, square to the chord, running outward
//!   from the stretch for as far as the operation cuts and a cutter's
//!   diameter more; less what is inside the models' outline, which is
//!   the model's own. A bar is the width asked for all the way out,
//!   whatever the outline does beside it, and it is the same bar from
//!   either face: the chord's ends are two places of the part.
//! - **A bar ends at the first other model it meets** ([`meets_mm`]):
//!   any model of the project but the tab's own, named by the operation
//!   or not, so every operation of either side has the same bar. A tab
//!   belongs to its model and holds that model (functional spec,
//!   capability 163): it is no bridge through a neighbour to the stock
//!   beyond it, and what stands between the two models holds neither
//!   (`held.rs`). Another arm of the tab's own model does not end it.
//! - In height it is `thickness / 2` either side of the **edge line**
//!   where it stands, and never above the stock top: the view of the
//!   other face reads the edge line at `T −` this one's, so the two
//!   views hold one body, the thickness asked for. Each view takes the
//!   highest the line is within a stretch of the rim
//!   ([`super::super::rim::STRETCH_MM`]) of the tab's middle, so where
//!   the line climbs each side errs towards leaving stock.
//!
//! [`Bridge::holds`] is exact for that body grown by a distance, or
//! holds more: a cutter whose centre it does not hold is clear of the
//! body in plan. Every strategy has the tab through the surface's floor
//! ([`TabFootprint`]) and a rough through [`Bridge::column`], the bar
//! itself.
//!
//! **What else is held to it.** Every cut but a surface operation's is
//! held to the same bar by the emitter (S39, twins-and-through
//! capability 280), through [`bodies`]: the bar out to the stock's edge,
//! up to its top as one side's view reads the edge line, and a tab only
//! across the cut round the model, where the cutter of an operation that
//! names the model can be. Beyond that it is standing stock.
//!
//! Y-up: an outline is made counter-clockwise by [`Contour::new`]
//! whatever a file or a mirrored instance gave, so the outside is on
//! the right of the way it runs, and the bar's direction is the chord's
//! right-hand normal. Nothing else here reads a winding.

use super::super::Surface;
use super::super::held::no_view;
use super::super::kept::Outline;
use super::super::rim::{Rim, STRETCH_MM};
use super::{
    BOUNDARY_TOLERANCE_MM, Placed, Plan, TabFootprint, grown, model_outline, single_region,
    stretch_of, target_of, united,
};
use crate::context::{check_diameter, thickness_mm, tool_of};
use crate::error::{CamError, ModelTabProblem};
use dc_geometry::{
    Contour, EPS_MM, Point, Polyline, Rect, Region, Vec2, Vertex, difference, intersection,
    nearest_point,
};
use dc_project::{Face, InstanceId, ModelTab, Operation, OperationId, Project, TabId, Turn};
use std::sync::Arc;

/// How far outside the outline the edge line is read for a tab, mm:
/// past the thousandth of a millimetre the outline's booleans keep.
const PROBE_MM: f64 = 0.01;

/// The shortest chord a bar is square to, mm: a tab as wide as its
/// whole outline has none.
const CHORD_LEAST_MM: f64 = 1e-6;

/// How far past a cutter's radius the models' outline is asked for its
/// distance, mm.
const MODEL_REACH_MM: f64 = 1.0;

/// The models an operation cuts, seen from above: what of a bar is the
/// model's own and no part of a tab.
#[derive(Debug)]
pub(crate) struct Models {
    regions: Vec<Region>,
    /// The outline's edges; `None` for an outline that encloses nothing.
    edges: Option<Outline>,
    /// How near an edge is found, mm.
    reach_mm: f64,
}

impl Models {
    fn of(outline: &[Region], radius_mm: f64) -> Self {
        let reach_mm = 2.0 * radius_mm + MODEL_REACH_MM;
        Self {
            regions: outline.to_vec(),
            edges: Outline::of(outline, reach_mm),
            reach_mm,
        }
    }

    fn contains(&self, p: Point) -> bool {
        self.edges.as_ref().is_some_and(|edges| edges.contains(p))
    }

    /// True when the outline is within `within_mm` of `p`; and for a
    /// distance past what is indexed, which is taken as near.
    fn edge_within(&self, p: Point, within_mm: f64) -> bool {
        within_mm >= self.reach_mm
            || self
                .edges
                .as_ref()
                .and_then(|edges| edges.edge_distance_mm(p))
                .is_some_and(|d_mm| d_mm <= within_mm)
    }
}

/// A model tab's bar (module docs).
#[derive(Debug, Clone)]
pub(crate) struct Bridge {
    /// The middle of the stretch's chord.
    origin: Point,
    /// Outward, square to the chord: a unit vector.
    out: Vec2,
    /// Half the tab's width, mm.
    half_width_mm: f64,
    /// How far behind the chord the bar begins, mm: where the outline
    /// bends inward, the stretch is behind its chord.
    back_mm: f64,
    /// How far outward of the chord it runs, mm.
    length_mm: f64,
    models: Arc<Models>,
}

impl Bridge {
    /// Where `p` is in the bar's own frame: outward of the chord, and
    /// across from its middle line, mm.
    fn offsets_mm(&self, p: Point) -> (f64, f64) {
        let (dx, dy) = (p.x - self.origin.x, p.y - self.origin.y);
        (
            dx * self.out.x + dy * self.out.y,
            dx * self.out.y - dy * self.out.x,
        )
    }

    /// How far `p` is from the bar, mm: 0 in it.
    fn distance_mm(&self, p: Point) -> f64 {
        let (outward_mm, across_mm) = self.offsets_mm(p);
        let along_mm = (-self.back_mm - outward_mm)
            .max(outward_mm - self.length_mm)
            .max(0.0);
        let beside_mm = (across_mm.abs() - self.half_width_mm).max(0.0);
        along_mm.hypot(beside_mm)
    }

    /// True when `p` is within `within_mm` of the body, and for some
    /// points that are not: never false for one that is. A point within
    /// that of the bar is held when it is outside the models' outline,
    /// or within that of the outline: a point deeper in a model has the
    /// model, and no tab, that near it.
    pub(super) fn holds(&self, p: Point, within_mm: f64) -> bool {
        if self.distance_mm(p) > within_mm {
            return false;
        }
        !self.models.contains(p) || self.models.edge_within(p, within_mm)
    }

    /// The bar's four corners, counter-clockwise.
    fn corners(&self) -> [Point; 4] {
        let at = |outward_mm: f64, across_mm: f64| {
            Point::new(
                self.origin.x + outward_mm * self.out.x + across_mm * self.out.y,
                self.origin.y + outward_mm * self.out.y - across_mm * self.out.x,
            )
        };
        let (h, back, front) = (self.half_width_mm, -self.back_mm, self.length_mm);
        [at(back, h), at(front, h), at(front, -h), at(back, -h)]
    }

    /// The box round the bar.
    fn bounds(&self) -> Rect {
        let [first, rest @ ..] = self.corners();
        rest.iter()
            .fold(Rect::from_point(first), |all, &p| all.including(p))
    }

    /// The bar seen from above, before the models are taken off; `None`
    /// for one of no length.
    fn rectangle(&self) -> Option<Region> {
        let ring = Polyline::new(
            self.corners()
                .iter()
                .map(|p| Vertex::line(p.x, p.y))
                .collect(),
            true,
        );
        Contour::new(ring).ok().and_then(single_region)
    }

    /// The body seen from above, as an area: the bar less the models'
    /// outline. What a Surface Rough keeps its cutter's edge out of at
    /// every level below the tab's top.
    pub(super) fn column(&self) -> Vec<Region> {
        let Some(bar) = self.rectangle() else {
            return Vec::new();
        };
        if self.models.regions.is_empty() {
            return vec![bar];
        }
        difference(&[bar], &self.models.regions, BOUNDARY_TOLERANCE_MM)
    }
}

/// What a surface is made of that a model's tabs are read from.
pub(crate) struct Around<'a> {
    /// The operation, for errors.
    pub op: &'a OperationId,
    /// Its targets.
    pub targets: &'a [InstanceId],
    /// Its cutter's radius, mm.
    pub radius_mm: f64,
    /// Its targets' outlines, united.
    pub outline: &'a [Region],
    /// Everywhere its cutter can be over.
    pub area: Rect,
    /// The stock top, mm.
    pub stock_top_z_mm: f64,
}

/// The footprints of the model tabs of `project` that stand on a target
/// of the operation `around` describes, each about the edge line `rim`
/// reads where it stands. None in a project with one side, which reads
/// no model tab and is cut as it was.
///
/// # Errors
///
/// [`CamError::SurfaceModelTab`] for a tab that cannot be left
/// standing: with a width or a thickness that is no size or a
/// thickness above the stock's, on no
/// outline, as wide as its whole outline, or where no edge line can be
/// read. A tab is never passed over: the file says it stands, and a
/// surface that did not hold it would cut it away.
pub(crate) fn footprints(
    project: &Project,
    around: &Around<'_>,
    rim: Option<&Rim>,
) -> Result<Vec<TabFootprint>, CamError> {
    if !project.stock.sides.is_two() {
        return Ok(Vec::new());
    }
    let models = Arc::new(Models::of(around.outline, around.radius_mm));
    let tabs: Vec<&ModelTab> = project
        .model_tabs
        .iter()
        .filter(|tab| around.targets.contains(&tab.instance))
        .collect();
    let mut outlines = Vec::new();
    if !tabs.is_empty() {
        for instance in &project.instances {
            let is_model = project
                .definitions
                .get(&instance.definition)
                .is_some_and(|d| d.model.is_some());
            if is_model {
                outlines.push((
                    instance.id.clone(),
                    model_outline(project, around.op, &instance.id)?,
                ));
            }
        }
    }
    tabs.into_iter()
        .map(|tab| {
            let others: Vec<Region> = outlines
                .iter()
                .filter(|(instance, _)| *instance != tab.instance)
                .flat_map(|(_, regions)| regions.iter().cloned())
                .collect();
            footprint(project, around, rim, tab, &models, &united(&others)).map_err(|problem| {
                CamError::SurfaceModelTab {
                    op: around.op.clone(),
                    tab: tab.id.clone(),
                    instance: tab.instance.clone(),
                    problem,
                }
            })
        })
        .collect()
}

/// True when a model tab of `project` stands on one of `targets` and is
/// read: in a project cut from two sides.
pub(crate) fn any(project: &Project, targets: &[InstanceId]) -> bool {
    project.stock.sides.is_two()
        && project
            .model_tabs
            .iter()
            .any(|tab| targets.contains(&tab.instance))
}

fn footprint(
    project: &Project,
    around: &Around<'_>,
    rim: Option<&Rim>,
    tab: &ModelTab,
    models: &Arc<Models>,
    others: &[Region],
) -> Result<TabFootprint, ModelTabProblem> {
    let size = |value_mm: f64| value_mm.is_finite() && value_mm > 0.0;
    if !(size(tab.width_mm)
        && size(tab.thickness_mm)
        && tab.thickness_mm <= around.stock_top_z_mm + EPS_MM)
    {
        return Err(ModelTabProblem::Size);
    }
    let (outline, at_mm) = on_outline(project, tab).ok_or(ModelTabProblem::NotOnOutline)?;
    let half_mm = tab.width_mm / 2.0;
    let point = |along_mm: f64| outline.point_at(along_mm).map(|(p, _)| p);
    let (Some(from), Some(to)) = (point(at_mm - half_mm), point(at_mm + half_mm)) else {
        return Err(ModelTabProblem::NotOnOutline);
    };
    let chord_mm = from.distance_to(to);
    if tab.width_mm >= outline.length_mm() || chord_mm < CHORD_LEAST_MM {
        return Err(ModelTabProblem::WiderThanOutline);
    }
    // Counter-clockwise, so the outside is on the right of the chord.
    let out = Vec2::new((to.y - from.y) / chord_mm, -(to.x - from.x) / chord_mm);
    let origin = Point::new(f64::midpoint(from.x, to.x), f64::midpoint(from.y, to.y));
    let outward_mm = |p: Point| (p.x - origin.x) * out.x + (p.y - origin.y) * out.y;
    let (stretch, _) = stretch_of(&outline, at_mm, half_mm);
    let back_mm = stretch.iter().map(|p| -outward_mm(*p)).fold(0.0, f64::max);
    let area = around.area;
    let farthest_mm = [
        area.min,
        Point::new(area.max.x, area.min.y),
        area.max,
        Point::new(area.min.x, area.max.y),
    ]
    .into_iter()
    .map(outward_mm)
    .fold(0.0, f64::max);
    let mut bridge = Bridge {
        origin,
        out,
        half_width_mm: half_mm,
        back_mm,
        length_mm: farthest_mm + 2.0 * around.radius_mm,
        models: Arc::clone(models),
    };
    if let Some(meets_mm) = meets_mm(&bridge, others) {
        bridge.length_mm = bridge.length_mm.min(meets_mm.max(0.0));
    }

    // The edge line just outside the outline, at the tab's middle and a
    // stretch of the rim either side of it: the highest of them.
    let rim = rim.ok_or(ModelTabProblem::NoEdgeLine)?;
    let edge_at = |along_mm: f64| {
        let p = point(along_mm)?;
        rim.edge_at(Point::new(p.x + PROBE_MM * out.x, p.y + PROBE_MM * out.y))
    };
    let middle_mm = edge_at(at_mm).ok_or(ModelTabProblem::NoEdgeLine)?;
    let edge_mm = [at_mm - STRETCH_MM, at_mm + STRETCH_MM]
        .into_iter()
        .filter_map(edge_at)
        .fold(middle_mm, f64::max);
    if !edge_mm.is_finite() {
        return Err(ModelTabProblem::NoEdgeLine);
    }
    let bounds = bridge.bounds();
    let by_mm = around.radius_mm;
    Ok(TabFootprint {
        reach: Some(Rect {
            min: Point::new(bounds.min.x - by_mm, bounds.min.y - by_mm),
            max: Point::new(bounds.max.x + by_mm, bounds.max.y + by_mm),
        }),
        radius_mm: around.radius_mm,
        top_z_mm: (edge_mm + tab.thickness_mm / 2.0).min(around.stock_top_z_mm),
        plan: Plan::Bridge(bridge),
    })
}

/// How far outward of its chord `bridge` first meets `others`, the
/// outlines of every model but the tab's own, mm: where the bar ends
/// (module docs). `None` when it meets none on its way out. The outlines
/// are read as chords within [`BOUNDARY_TOLERANCE_MM`] of their arcs,
/// and the bar ends that much sooner, so that it never reaches into a
/// curved neighbour.
fn meets_mm(bridge: &Bridge, others: &[Region]) -> Option<f64> {
    if others.is_empty() {
        return None;
    }
    let met = intersection(&[bridge.rectangle()?], others, BOUNDARY_TOLERANCE_MM);
    met.iter()
        .flat_map(|region| std::iter::once(region.outer()).chain(region.holes()))
        .flat_map(|contour| {
            contour
                .polyline()
                .with_arcs_flattened(BOUNDARY_TOLERANCE_MM)
                .vertices()
                .to_vec()
        })
        .map(|v| bridge.offsets_mm(Point::new(v.x, v.y)).0 - BOUNDARY_TOLERANCE_MM)
        .reduce(f64::min)
}

/// The outline `tab` is on, placed and counter-clockwise, and how far
/// along it the tab is, mm. `None` when its instance, definition or
/// profile is not in the project, or the profile is no closed outline.
fn on_outline(project: &Project, tab: &ModelTab) -> Option<(Polyline, f64)> {
    let instance = project.instances.iter().find(|i| i.id == tab.instance)?;
    let drawn = project
        .definitions
        .get(&instance.definition)?
        .profiles
        .get(tab.profile)?;
    let placed = instance.transform.apply_polyline(drawn).ok()?;
    let outline = Contour::new(placed).ok()?.polyline().clone();
    let at = instance.transform.apply(Point::new(tab.x_mm, tab.y_mm));
    let along_mm = nearest_point(&outline, at)?.along_mm;
    Some((outline, along_mm))
}

/// A model's tab as every cut but a surface operation's must miss it
/// (S39; twins-and-through capability 280): its bar out to the stock's
/// edge, from below up to its top as one side's view reads it, where the
/// bar is across the cut round the model (module docs).
#[derive(Debug, Clone)]
pub struct ModelTabBody {
    tab: TabId,
    instance: InstanceId,
    top_z_mm: f64,
    bridge: Bridge,
    across: Arc<Vec<Across>>,
    turn: Turn,
}

/// Where the cutter of one operation that names a model can be beside
/// it, in the frame of the side that operation cuts from.
#[derive(Debug)]
struct Across {
    /// Whether the frame is the other side's from the body's.
    turned: bool,
    /// The edges of where the cutter can be over.
    edges: Outline,
    /// How far from them [`Outline::edge_distance_mm`] answers, mm.
    reach_mm: f64,
}

impl Across {
    /// True when a point within `within_mm` of `p` is where the cutter
    /// can be over; and for a distance past what is indexed.
    fn holds(&self, p: Point, within_mm: f64) -> bool {
        within_mm >= self.reach_mm
            || self.edges.contains(p)
            || self
                .edges
                .edge_distance_mm(p)
                .is_some_and(|d_mm| d_mm <= within_mm)
    }
}

impl ModelTabBody {
    /// The tab's id.
    #[must_use]
    pub const fn tab(&self) -> &TabId {
        &self.tab
    }

    /// The model's instance the tab stands on.
    #[must_use]
    pub const fn instance(&self) -> &InstanceId {
        &self.instance
    }

    /// The tab's top, mm above the stock bottom of the side's view.
    #[must_use]
    pub const fn top_z_mm(&self) -> f64 {
        self.top_z_mm
    }

    /// The box round the bar, in the side's view.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        self.bridge.bounds()
    }

    /// True when a point within `within_mm` of `p`, in the side's view,
    /// is in the body seen from above; and for some points that are not
    /// (never false for one that is): within that of the bar outside the
    /// models, and of where the cutter of an operation that names the
    /// model can be.
    #[must_use]
    pub fn reaches(&self, p: Point, within_mm: f64) -> bool {
        self.bridge.holds(p, within_mm)
            && self.across.iter().any(|across| {
                let at = if across.turned { self.turn.point(p) } else { p };
                across.holds(at, within_mm)
            })
    }
}

/// The bodies of the tabs on models of `project` that the cuts of side
/// `face` must miss (S39; twins-and-through capability 280), in the
/// order of [`Project::model_tabs`]: none with one side, for a tab on a
/// drawn shape (each side's view holds that as a Profile's), or for a
/// model no enabled operation of either side names, round which nothing
/// cuts. Each is made in `face`'s view: its bar as [`footprints`] makes
/// it for every surface operation, run out to the stock's edge, its top
/// from that view's edge line; across the cut round the model, which is
/// where the cutter of each enabled operation of either side that names
/// the model can be: a surface operation's over its domain, any other's
/// within its widest tool's diameter, and a Profile's lead, of the
/// model's outline.
///
/// # Errors
///
/// What stops a surface operation that names a tabbed model from being
/// read ([`Surface::of_rough`], [`Surface::of_finish`]), a tool, a
/// target or an outline that cannot be read, and
/// [`CamError::SurfaceModelTab`] for a tab that cannot be made: a tab
/// not known is not cut past.
pub fn bodies(project: &Project, face: Face) -> Result<Vec<ModelTabBody>, CamError> {
    if !project.stock.sides.is_two() {
        return Ok(Vec::new());
    }
    let tabbed: Vec<&InstanceId> = {
        let mut tabbed: Vec<&InstanceId> = Vec::new();
        for tab in &project.model_tabs {
            if !project.is_drawn_shape(&tab.instance) && !tabbed.contains(&&tab.instance) {
                tabbed.push(&tab.instance);
            }
        }
        tabbed
    };
    if tabbed.is_empty() {
        return Ok(Vec::new());
    }
    let turn = Turn::of(project).map_err(no_view)?;
    let stock_top_z_mm = thickness_mm(project)?;
    // How far the edges of where a cutter can be are asked about: past
    // the widest tool's radius, the most a cut's tool is grown by.
    let widest_mm = project
        .tools
        .iter()
        .map(|t| t.diameter_mm / 2.0)
        .filter(|r_mm| r_mm.is_finite())
        .fold(0.0, f64::max);
    let reach_mm = widest_mm + MODEL_REACH_MM;
    // Where the cut round each tabbed model goes, and the first
    // operation that cuts round it, which names an error.
    let mut cut_round: Vec<(Vec<Across>, Option<OperationId>)> =
        tabbed.iter().map(|_| (Vec::new(), None)).collect();
    for side in [Face::Top, Face::Bottom] {
        let view = project.on_side(side).map_err(no_view)?;
        for operation in view.operations.iter().filter(|o| o.enabled()) {
            let named: Vec<(usize, &InstanceId)> = tabbed
                .iter()
                .enumerate()
                .filter(|(_, instance)| operation.targets().contains(instance))
                .map(|(k, instance)| (k, *instance))
                .collect();
            if named.is_empty() {
                continue;
            }
            let id = operation.id();
            let swept: Vec<Vec<Region>> = match operation {
                Operation::SurfaceRough(op) => {
                    let surface = Surface::of_rough(&view, op)?;
                    let area = grown(&surface.domain, surface.tip.radius_mm());
                    named.iter().map(|_| area.clone()).collect()
                }
                Operation::SurfaceFinish(op) => {
                    let surface = Surface::of_finish(&view, op)?;
                    let area = grown(&surface.domain, surface.tip.radius_mm());
                    named.iter().map(|_| area.clone()).collect()
                }
                other => {
                    let mut widest_mm: f64 = 0.0;
                    for tool in other.board_run_tools(dc_project::Board::Female) {
                        let tool = tool_of(&view, id, tool)?;
                        check_diameter(tool)?;
                        widest_mm = widest_mm.max(tool.diameter_mm);
                    }
                    let lead_mm = match other {
                        Operation::Profile(profile) => profile.lead.as_ref().map_or(0.0, |lead| {
                            2.0 * lead.radius_mm.abs() + lead.overcut_mm.abs()
                        }),
                        _ => 0.0,
                    };
                    named
                        .iter()
                        .map(|(_, instance)| {
                            let outline = model_outline(&view, id, instance)?;
                            Ok(grown(&outline, widest_mm + lead_mm))
                        })
                        .collect::<Result<_, CamError>>()?
                }
            };
            for (&(k, _), area) in named.iter().zip(swept) {
                let Some(edges) = Outline::of(&area, reach_mm) else {
                    continue;
                };
                if let Some((across, first)) = cut_round.get_mut(k) {
                    across.push(Across {
                        turned: side != face,
                        edges,
                        reach_mm,
                    });
                    first.get_or_insert_with(|| id.clone());
                }
            }
        }
    }
    let view = project.on_side(face).map_err(no_view)?;
    let stock = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(project.stock.width_mm, project.stock.height_mm),
    };
    let mut bodies = Vec::new();
    for (instance, (across, first)) in tabbed.iter().zip(cut_round) {
        let Some(op) = first else {
            continue;
        };
        let target = target_of(&view, &op, instance)?;
        let outline = united(&target.outline);
        let rim = match &target.placed {
            Placed::Mesh { mesh, .. } => Rim::of(&outline, mesh, Some(turn.mid_z_mm())),
            _ => None,
        };
        let targets = [(*instance).clone()];
        let around = Around {
            op: &op,
            targets: &targets,
            // The widest tool's radius: the models' outline is asked
            // that near, so a cutter inside a model's curved outline is
            // not taken to reach the bar behind its chord.
            radius_mm: widest_mm,
            outline: &outline,
            area: stock,
            stock_top_z_mm,
        };
        let made = footprints(&view, &around, rim.as_ref())?;
        let tabs = project
            .model_tabs
            .iter()
            .filter(|tab| &tab.instance == *instance);
        let across = Arc::new(across);
        for (tab, footprint) in tabs.zip(made) {
            let Plan::Bridge(bridge) = footprint.plan else {
                continue;
            };
            bodies.push(ModelTabBody {
                tab: tab.id.clone(),
                instance: tab.instance.clone(),
                top_z_mm: footprint.top_z_mm,
                bridge,
                across: Arc::clone(&across),
                turn,
            });
        }
    }
    Ok(bodies)
}
