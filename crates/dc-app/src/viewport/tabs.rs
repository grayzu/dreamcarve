// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Placed tabs on the Viewport (`docs/specs/phase-4/design.md`,
//! "Architecture → Tabs"; functional spec, capability 69; ADR-0005): where
//! a dragged tab lands ([`tab_drag`]), which outline point the Tab tool
//! clicked ([`outline_at`]) and the tab it adds there ([`add_tab`]), which
//! tab a click lands on ([`tab_at`], so tabs win over the shape they sit
//! on), which tabs no enabled Profile crosses ([`crossings`], drawn
//! hollow), and the Properties panel's edits of a tab's size and shape
//! ([`edit`]).
//!
//! **A model's tabs** (two-sided functional spec, capability 163; slice
//! 34). In a two-sided project the Tab tool on a model places a model
//! tab ([`dc_project::ModelTab`]) where it places a Profile's tab on a
//! shape: on the outline at the click, with the default width and
//! thickness. It is dragged, edited and deleted as a Profile's tab is,
//! by the commands of its own list (`AddModelTab`, `UpdateModelTabs`;
//! `DeleteTabs` takes either). One id space holds both lists. A
//! one-sided project's Tab tool is what it was: a Profile's tab, on a
//! model too.
//!
//! A tab's point is in its instance's definition space, so it follows the
//! instance when it moves, rotates, mirrors or scales. A drag and the Tab
//! tool both take the pointer's project point into definition space with
//! the instance's inverse transform and snap it to the nearest point of
//! the definition's profile there: on the outline, never off it.

use std::collections::BTreeMap;

use dc_geometry::{Contour, Point, Polyline, Vec2, nearest_point};
use dc_project::{
    InstanceId, MODEL_TAB_THICKNESS_MM, MODEL_TAB_WIDTH_MM, ModelTab, Operation, OperationId,
    PlacedTab, Project, TabId, TabShape,
};

use crate::command::Command;
use crate::error::CommandError;
use crate::prefs::TabSize;
use crate::scene::{Scene, TabMark};
use crate::strings::{StrKey, Strings};
use crate::viewport::camera::{Camera, Pos};

/// A point of an instance's outline, as the Tab tool clicked it.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlinePoint {
    /// The instance.
    pub instance: InstanceId,
    /// The outline: an index into its definition's profiles.
    pub profile: usize,
    /// The point, in the instance's definition space, mm, on the outline.
    pub at_mm: Point,
}

/// The definition-space profile `profile` of `instance`, and the
/// instance's inverse transform.
fn definition_profile<'p>(
    project: &'p Project,
    instance: &InstanceId,
    profile: usize,
) -> Option<(&'p Polyline, dc_geometry::Transform)> {
    let instance = project.instances.iter().find(|i| i.id == *instance)?;
    let outline = project
        .definitions
        .get(&instance.definition)?
        .profiles
        .get(profile)?;
    Some((outline, instance.transform.inverse()?))
}

/// Where dragging `tab` to project point `to_mm` puts it: the nearest
/// point of its own profile to `to_mm` taken into definition space, as
/// `(x_mm, y_mm)` for [`Command::MoveTab`]. The tab's own point when its
/// instance, definition or profile is not in the project, or the
/// instance's transform cannot be inverted.
#[must_use]
pub fn tab_drag(project: &Project, tab: &PlacedTab, to_mm: Point) -> (f64, f64) {
    definition_profile(project, &tab.instance, tab.profile)
        .and_then(|(outline, inverse)| nearest_point(outline, inverse.apply(to_mm)))
        .map_or((tab.x_mm, tab.y_mm), |near| (near.point.x, near.point.y))
}

/// Where `tab` is drawn, in project space: its point placed by its
/// instance's transform, and the unit direction of its outline at the
/// outline's point nearest it, along which its span runs (the X axis when
/// the outline has no length there). `None` when its instance is not in
/// the project.
#[must_use]
pub fn tab_frame(project: &Project, tab: &PlacedTab) -> Option<(Point, Vec2)> {
    frame_on(project, &tab.instance, tab.profile, tab.x_mm, tab.y_mm)
        .map(|(at_mm, tangent, _)| (at_mm, tangent))
}

/// A tab's point `(x_mm, y_mm)` on outline `profile` of `instance`,
/// placed, the outline's direction there and the placed outline.
fn frame_on(
    project: &Project,
    instance: &InstanceId,
    profile: usize,
    x_mm: f64,
    y_mm: f64,
) -> Option<(Point, Vec2, Option<Polyline>)> {
    let instance = project.instances.iter().find(|i| i.id == *instance)?;
    let at_mm = instance.transform.apply(Point::new(x_mm, y_mm));
    let outline = project
        .definitions
        .get(&instance.definition)
        .and_then(|d| d.profiles.get(profile))
        .and_then(|p| instance.transform.apply_polyline(p).ok());
    let tangent = outline
        .as_ref()
        .and_then(|outline| {
            let near = nearest_point(outline, at_mm)?;
            outline.point_at(near.along_mm).map(|(_, t)| t)
        })
        .unwrap_or(Vec2::new(1.0, 0.0));
    Some((at_mm, tangent, outline))
}

/// How far off the outline the side a model tab runs to is told, mm.
const OUTSIDE_PROBE_MM: f64 = 0.05;

/// Where model tab `tab` is drawn, in project space: its point placed by
/// its instance's transform, the outline's direction there, and the
/// unit direction square to it that points off the model, across the cut
/// round it, along which the tab runs (capability 163: a bridge from the
/// model to the stock standing round it). `None` when its instance is
/// not in the project.
#[must_use]
pub fn model_tab_frame(project: &Project, tab: &ModelTab) -> Option<(Point, Vec2, Vec2)> {
    let (at_mm, tangent, outline) =
        frame_on(project, &tab.instance, tab.profile, tab.x_mm, tab.y_mm)?;
    let right = Vec2::new(tangent.y, -tangent.x);
    let probe = Point::new(
        at_mm.x + right.x * OUTSIDE_PROBE_MM,
        at_mm.y + right.y * OUTSIDE_PROBE_MM,
    );
    let inside = outline
        .and_then(|outline| Contour::new(outline).ok())
        .is_some_and(|contour| contour.contains_point(probe));
    let outward = if inside {
        Vec2::new(-right.x, -right.y)
    } else {
        right
    };
    Some((at_mm, tangent, outward))
}

/// Where a drag of tab `id`, of either list, to project point `to_mm`
/// puts it: the nearest point of its own outline, definition space.
/// `None` when the project has no such tab.
#[must_use]
pub fn drag_point(project: &Project, id: &TabId, to_mm: Point) -> Option<(f64, f64)> {
    if let Some(tab) = project.tabs.iter().find(|t| t.id == *id) {
        return Some(tab_drag(project, tab, to_mm));
    }
    let tab = project.model_tabs.iter().find(|t| t.id == *id)?;
    Some(
        definition_profile(project, &tab.instance, tab.profile)
            .and_then(|(outline, inverse)| nearest_point(outline, inverse.apply(to_mm)))
            .map_or((tab.x_mm, tab.y_mm), |near| (near.point.x, near.point.y)),
    )
}

/// What a tab moves by less than this is where it was, mm.
const NO_MOVE_MM: f64 = 1e-12;

/// The command that puts tab `id`, of either list, at `(x_mm, y_mm)` of
/// its outline, definition space: a Profile's tab's `MoveTab`, a model
/// tab's `UpdateModelTabs`. `None` when it is there already, or the
/// project has no such tab.
#[must_use]
pub fn moved(project: &Project, id: &TabId, x_mm: f64, y_mm: f64) -> Option<Command> {
    let changed = |x: f64, y: f64| (x - x_mm).abs() > NO_MOVE_MM || (y - y_mm).abs() > NO_MOVE_MM;
    if let Some(tab) = project.tabs.iter().find(|t| t.id == *id) {
        return changed(tab.x_mm, tab.y_mm).then(|| Command::MoveTab {
            id: id.clone(),
            x_mm,
            y_mm,
        });
    }
    let tab = project.model_tabs.iter().find(|t| t.id == *id)?;
    changed(tab.x_mm, tab.y_mm).then(|| {
        Command::UpdateModelTabs(vec![ModelTab {
            x_mm,
            y_mm,
            ..tab.clone()
        }])
    })
}

/// Where tab `id`, of either list, stands in project space: a Profile's
/// tab at the point of its outline it is cut at
/// ([`dc_job::tabs::tab_point`]), a model's at its own point placed by
/// its instance. `None` when the project has no such tab, or its
/// instance is not in the project. The Design Tree's tab rows show it.
#[must_use]
pub fn tab_point(project: &Project, id: &TabId) -> Option<Point> {
    if let Some(tab) = project.tabs.iter().find(|t| t.id == *id) {
        return dc_job::tabs::tab_point(project, tab);
    }
    let tab = project.model_tabs.iter().find(|t| t.id == *id)?;
    model_tab_frame(project, tab).map(|(at_mm, ..)| at_mm)
}

/// Where tab `id`, of either list, is drawn while dragged to
/// `(x_mm, y_mm)` of its outline: as [`tab_frame`] has it there.
#[must_use]
pub fn frame_at(project: &Project, id: &TabId, x_mm: f64, y_mm: f64) -> Option<(Point, Vec2)> {
    let (instance, profile) = project
        .tabs
        .iter()
        .find(|t| t.id == *id)
        .map(|t| (&t.instance, t.profile))
        .or_else(|| {
            project
                .model_tabs
                .iter()
                .find(|t| t.id == *id)
                .map(|t| (&t.instance, t.profile))
        })?;
    frame_on(project, instance, profile, x_mm, y_mm).map(|(at_mm, tangent, _)| (at_mm, tangent))
}

/// The outline point under pane point `at`, for the Tab tool: of the
/// visible shapes' outlines within `tolerance_px`, the nearest (the
/// topmost on a tie), its instance and profile, and the point of it
/// nearest the click in definition space. `None` when no outline is that
/// close.
#[must_use]
pub fn outline_at(
    scene: &Scene,
    project: &Project,
    camera: &Camera,
    at: Pos,
    tolerance_px: f64,
) -> Option<OutlinePoint> {
    let p = camera.to_world(at);
    let tolerance_mm = camera.px_to_mm(tolerance_px);
    let mut best: Option<(f64, &InstanceId, usize, Point)> = None;
    for shape in scene.shapes() {
        let Some(bounds) = shape.bounds else {
            continue;
        };
        if p.x < bounds.min.x - tolerance_mm
            || p.x > bounds.max.x + tolerance_mm
            || p.y < bounds.min.y - tolerance_mm
            || p.y > bounds.max.y + tolerance_mm
        {
            continue;
        }
        for (profile, outline) in shape.outlines.iter().enumerate() {
            let Some(near) = nearest_point(outline, p) else {
                continue;
            };
            // Later shapes draw on top, so they win a tie.
            if near.gap_mm <= tolerance_mm && best.is_none_or(|(gap, ..)| near.gap_mm <= gap) {
                best = Some((near.gap_mm, &shape.instance, profile, near.point));
            }
        }
    }
    let (_, instance, profile, point) = best?;
    let (outline, inverse) = definition_profile(project, instance, profile)?;
    let at_mm = nearest_point(outline, inverse.apply(point))?.point;
    Some(OutlinePoint {
        instance: instance.clone(),
        profile,
        at_mm,
    })
}

/// The next free tab id, `tab<n>`: one more than the largest `n` the
/// project uses, as `tabs place` numbers them.
#[must_use]
pub fn next_tab_id(project: &Project) -> TabId {
    // A model's tabs share the id space ([`dc_job::sides::next_tab_id`],
    // which `dreamcarve tabs add` numbers with too).
    dc_job::sides::next_tab_id(project)
}

/// The Tab tool's command: a tab at `at` with `size` (the last-used, from
/// [`Prefs::tab`](crate::Prefs)) under the next free id. Like a tab
/// `tabs place --at` puts on an outline it does not hold a slug
/// (`holds_slug: false`), so a tab on a hole warns `tab_on_hole`.
#[must_use]
pub fn add_tab(project: &Project, at: &OutlinePoint, size: TabSize) -> Command {
    add_tab_on(project, at, size, dc_project::Face::Top)
}

/// [`add_tab`] on side `face` of a two-sided project: a Profile's tab
/// belongs to a side (two-sided functional spec, capability 155), the
/// one being looked at when it is placed. With one side the tab is the
/// top's, whatever `face` says.
///
/// On a model of a two-sided project it is a model's tab
/// (`AddModelTab`, capability 163), which belongs to the model and to
/// neither side, [`MODEL_TAB_WIDTH_MM`] wide and
/// [`MODEL_TAB_THICKNESS_MM`] thick: the panel changes both.
#[must_use]
pub fn add_tab_on(
    project: &Project,
    at: &OutlinePoint,
    size: TabSize,
    face: dc_project::Face,
) -> Command {
    if on_a_model(project, &at.instance) {
        return Command::AddModelTab(ModelTab {
            id: next_tab_id(project),
            instance: at.instance.clone(),
            profile: at.profile,
            x_mm: at.at_mm.x,
            y_mm: at.at_mm.y,
            width_mm: MODEL_TAB_WIDTH_MM,
            thickness_mm: MODEL_TAB_THICKNESS_MM,
            shape: dc_project::TabShape::Rect,
        });
    }
    // A drawn shape's tab in a two-sided project is the shape's, which
    // both sides leave (twins-and-through capabilities 233 and 235): the
    // last width and shape, the default thickness.
    if on_a_drawn_shape(project, &at.instance) {
        return Command::AddModelTab(ModelTab {
            id: next_tab_id(project),
            instance: at.instance.clone(),
            profile: at.profile,
            x_mm: at.at_mm.x,
            y_mm: at.at_mm.y,
            width_mm: size.width_mm,
            thickness_mm: dc_project::shape_tab_thickness_mm(&project.stock),
            shape: size.shape,
        });
    }
    let face = if project.stock.sides.is_two() {
        face
    } else {
        dc_project::Face::Top
    };
    Command::AddTab(PlacedTab {
        id: next_tab_id(project),
        instance: at.instance.clone(),
        profile: at.profile,
        x_mm: at.at_mm.x,
        y_mm: at.at_mm.y,
        width_mm: size.width_mm,
        height_mm: size.height_mm,
        shape: size.shape,
        holds_slug: Some(false),
        face,
    })
}

/// Whether the Tab tool places a drawn shape's two-sided tab on
/// `instance` (twins-and-through capability 235): an instance of a drawn
/// shape in a two-sided project.
#[must_use]
pub fn on_a_drawn_shape(project: &Project, instance: &InstanceId) -> bool {
    project.stock.sides.is_two() && project.is_drawn_shape(instance)
}

/// Whether the Tab tool places a model's tab on `instance`: an instance
/// of a model in a two-sided project.
#[must_use]
pub fn on_a_model(project: &Project, instance: &InstanceId) -> bool {
    project.stock.sides.is_two()
        && project
            .instances
            .iter()
            .find(|i| i.id == *instance)
            .and_then(|i| project.definitions.get(&i.definition))
            .is_some_and(|d| d.model.is_some())
}

/// What leaves model tab `tab` standing, in operation order: for a
/// drawn shape's, the enabled Profiles of either side that cut its
/// outline ([`dc_job::tabs::bridge`]); for a model's, the enabled
/// surface operations of either side that cut round the model
/// ([`cut_round`]). None draws the tab hollow.
#[must_use]
pub fn left_standing_by(project: &Project, tab: &ModelTab) -> Vec<OperationId> {
    if project.is_drawn_shape(&tab.instance) {
        return dc_job::tabs::bridge(project, &tab.id)
            .map(|bridge| bridge.by.into_iter().map(|(op, _)| op).collect())
            .unwrap_or_default();
    }
    cut_round(project, &tab.instance)
}

/// What the Properties panel says of drawn shape tab `id` of a two-sided
/// project (twins-and-through capability 235): the bridge both sides
/// leave and the Profiles that leave it, each with its side, or that
/// none cuts round it yet. `None` for any other tab.
#[must_use]
pub fn bridge_line(project: &Project, strings: &Strings, id: &TabId) -> Option<String> {
    let bridge = dc_job::tabs::bridge(project, id)?;
    if bridge.by.is_empty() {
        return Some(strings.get(StrKey::PlacementTabBridgeNone).to_owned());
    }
    let side = |face: dc_project::Face| {
        strings.get(match face {
            dc_project::Face::Top => StrKey::PlacementTabBridgeTop,
            dc_project::Face::Bottom => StrKey::PlacementTabBridgeBottom,
        })
    };
    let names: Vec<String> = bridge
        .by
        .iter()
        .filter_map(|(op, face)| {
            let name = project.operations.iter().find(|o| o.id() == op)?.name();
            Some(format!("{name} ({})", side(*face)))
        })
        .collect();
    let units = project.display_units;
    let decimals = match units {
        dc_project::Units::Mm => 2,
        dc_project::Units::Inch => 3,
    };
    Some(strings.fmt(
        StrKey::PlacementTabBridge,
        &[
            (
                "thickness",
                &crate::units::format(bridge.thickness_mm(), units, decimals),
            ),
            ("names", &names.join(", ")),
        ],
    ))
}

/// The enabled surface operations of either side that cut round the
/// model `instance` places, in operation order: those a model's tab
/// stands in. None draws the tab hollow: nothing is cut there for it to
/// hold.
#[must_use]
pub fn cut_round(project: &Project, instance: &InstanceId) -> Vec<OperationId> {
    project
        .operations
        .iter()
        .filter(|op| match op {
            Operation::SurfaceRough(rough) => rough.enabled && rough.targets.contains(instance),
            Operation::SurfaceFinish(finish) => finish.enabled && finish.targets.contains(instance),
            _ => false,
        })
        .map(|op| op.id().clone())
        .collect()
}

/// The enabled Profiles that cross each placed tab
/// (`dc_job::tabs::crossed_by`), in operation order, by tab. A Profile
/// that cannot be cut crosses none. A tab missing here is crossed by none
/// and is drawn hollow. Computed with the Scene, once per snapshot.
#[must_use]
pub fn crossings(project: &Project) -> BTreeMap<TabId, Vec<OperationId>> {
    let mut crossed: BTreeMap<TabId, Vec<OperationId>> = BTreeMap::new();
    if project.tabs.is_empty() {
        return crossed;
    }
    for op in &project.operations {
        let Operation::Profile(profile) = op else {
            continue;
        };
        if !profile.enabled {
            continue;
        }
        for id in dc_job::tabs::crossed_by(project, profile).unwrap_or_default() {
            crossed.entry(id).or_default().push(profile.id.clone());
        }
    }
    crossed
}

/// The placed tabs no enabled Profile crosses, in project order: those
/// the Viewport draws hollow (and `check` warns `tab_not_crossed` for).
#[must_use]
pub fn hollow(project: &Project) -> Vec<TabId> {
    let crossed = crossings(project);
    project
        .tabs
        .iter()
        .filter(|t| !crossed.contains_key(&t.id))
        .map(|t| t.id.clone())
        .collect()
}

/// The distance from `p` to the segment `a`–`b`, mm.
fn segment_distance_mm(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length2 = dx * dx + dy * dy;
    let t = if length2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance_to(Point::new(a.x + t * dx, a.y + t * dy))
}

/// The ends of `mark`'s span along its outline, mm in project space:
/// its width long, centred on its point.
#[must_use]
pub fn span(mark: &TabMark) -> (Point, Point) {
    let half = mark.width_mm / 2.0;
    let (tx, ty) = (mark.tangent.x * half, mark.tangent.y * half);
    (
        Point::new(mark.at_mm.x - tx, mark.at_mm.y - ty),
        Point::new(mark.at_mm.x + tx, mark.at_mm.y + ty),
    )
}

/// The tab under pane point `at`: of the tabs on visible shapes whose
/// span ([`span`]) is within `tolerance_px`, the nearest, the last in the
/// project on a tie. Tabs win a click over the shape they sit on
/// ([`crate::viewport::pick::pick`]).
#[must_use]
pub fn tab_at(scene: &Scene, camera: &Camera, at: Pos, tolerance_px: f64) -> Option<TabId> {
    let p = camera.to_world(at);
    let tolerance_mm = camera.px_to_mm(tolerance_px);
    let mut best: Option<(f64, &TabId)> = None;
    for mark in scene
        .tabs()
        .iter()
        .filter(|m| scene.shape(&m.instance).is_some())
    {
        let (a, b) = span(mark);
        let d = segment_distance_mm(p, a, b);
        if d <= tolerance_mm && best.is_none_or(|(gap, _)| d <= gap) {
            best = Some((d, &mark.id));
        }
    }
    best.map(|(_, id)| id.clone())
}

/// A change the Properties panel makes to the selected tabs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TabEdit {
    /// The width, mm.
    Width(f64),
    /// The height above the stock bottom, mm.
    Height(f64),
    /// The cross-section.
    Shape(TabShape),
    /// A model's tab's thickness, mm (capability 163).
    Thickness(f64),
}

/// What the selected tabs share: each value when every tab has it, else
/// `None` (the panel's *Mixed*).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TabValues {
    /// The common width, mm.
    pub width_mm: Option<f64>,
    /// The common height, mm.
    pub height_mm: Option<f64>,
    /// The common shape.
    pub shape: Option<TabShape>,
    /// The common thickness of the model tabs among them, mm.
    pub thickness_mm: Option<f64>,
}

/// The tabs of `project` named by `ids`, in project order.
fn selected<'p>(project: &'p Project, ids: &[TabId]) -> Vec<&'p PlacedTab> {
    project
        .tabs
        .iter()
        .filter(|t| ids.contains(&t.id))
        .collect()
}

/// The model tabs of `project` named by `ids`, in project order.
fn selected_models<'p>(project: &'p Project, ids: &[TabId]) -> Vec<&'p ModelTab> {
    project
        .model_tabs
        .iter()
        .filter(|t| ids.contains(&t.id))
        .collect()
}

/// Whether `ids` are all model tabs of `project`, and there is one: the
/// Properties panel then shows a model tab's Width and Thickness.
#[must_use]
pub fn of_models(project: &Project, ids: &[TabId]) -> bool {
    !ids.is_empty()
        && ids
            .iter()
            .all(|id| project.model_tabs.iter().any(|t| t.id == *id))
}

/// The value every one of `values` has, to the bit; `None` when they
/// differ or there is none.
fn common(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let mut values = values.into_iter();
    let first = values.next()?;
    values
        .all(|v| v.to_bits() == first.to_bits())
        .then_some(first)
}

/// The values the selected tabs share, of either list; `None` when none
/// is in the project. A height and a shape are a Profile's tabs', a
/// thickness a model's.
#[must_use]
pub fn values(project: &Project, ids: &[TabId]) -> Option<TabValues> {
    let tabs = selected(project, ids);
    let models = selected_models(project, ids);
    if tabs.is_empty() && models.is_empty() {
        return None;
    }
    Some(TabValues {
        width_mm: common(
            tabs.iter()
                .map(|t| t.width_mm)
                .chain(models.iter().map(|t| t.width_mm)),
        ),
        height_mm: common(tabs.iter().map(|t| t.height_mm)),
        shape: {
            // A Profile's tabs, and a drawn shape's two-sided ones, have a
            // shape; a model's has none.
            let mut shapes = tabs.iter().map(|t| t.shape).chain(
                models
                    .iter()
                    .filter(|t| project.is_drawn_shape(&t.instance))
                    .map(|t| t.shape),
            );
            let first = shapes.next();
            first.filter(|shape| shapes.all(|s| s == *shape))
        },
        thickness_mm: common(models.iter().map(|t| t.thickness_mm)),
    })
}

/// The command that applies `edit` to every selected tab, one undo step
/// ([`Command::UpdateTabs`] for a Profile's tabs,
/// [`Command::UpdateModelTabs`] for a model's). A height and a shape
/// change only a Profile's tabs, a thickness only a model's.
///
/// # Errors
///
/// [`CommandError::NothingSelected`] when none of `ids` is a tab of the
/// project; [`CommandError::InvalidValue`] for a width, height or
/// thickness that is not a positive number; [`CommandError::NothingToDo`]
/// when every tab already has the value; [`CommandError::MixedTabs`] for
/// a width over tabs of both lists.
pub fn edit(project: &Project, ids: &[TabId], edit: TabEdit) -> Result<Command, CommandError> {
    let tabs = selected(project, ids);
    let models = selected_models(project, ids);
    if tabs.is_empty() && models.is_empty() {
        return Err(CommandError::NothingSelected);
    }
    if let TabEdit::Thickness(value) = edit
        && !(value.is_finite() && value > 0.0)
    {
        return Err(CommandError::InvalidValue {
            field: "model_tabs[].thickness_mm",
            value,
        });
    }
    match edit {
        TabEdit::Width(value) if !(value.is_finite() && value > 0.0) => {
            return Err(CommandError::InvalidValue {
                field: "tabs[].width_mm",
                value,
            });
        }
        TabEdit::Height(value) if !(value.is_finite() && value > 0.0) => {
            return Err(CommandError::InvalidValue {
                field: "tabs[].height_mm",
                value,
            });
        }
        _ => {}
    }
    let changed: Vec<PlacedTab> = tabs
        .into_iter()
        .map(|tab| {
            let mut next = tab.clone();
            match edit {
                TabEdit::Width(v) => next.width_mm = v,
                TabEdit::Height(v) => next.height_mm = v,
                TabEdit::Shape(s) => next.shape = s,
                TabEdit::Thickness(_) => {}
            }
            next
        })
        .filter(|next| project.tabs.iter().all(|t| t != next))
        .collect();
    let changed_models: Vec<ModelTab> = models
        .into_iter()
        .map(|tab| {
            let mut next = tab.clone();
            match edit {
                TabEdit::Width(v) => next.width_mm = v,
                TabEdit::Thickness(v) => next.thickness_mm = v,
                // A drawn shape's two-sided tab has a shape; a model's not.
                TabEdit::Shape(shape) if project.is_drawn_shape(&tab.instance) => {
                    next.shape = shape;
                }
                TabEdit::Height(_) | TabEdit::Shape(_) => {}
            }
            next
        })
        .filter(|next| project.model_tabs.iter().all(|t| t != next))
        .collect();
    match (changed.is_empty(), changed_models.is_empty()) {
        (true, true) => Err(CommandError::NothingToDo),
        (false, true) => Ok(Command::UpdateTabs(changed)),
        (true, false) => Ok(Command::UpdateModelTabs(changed_models)),
        (false, false) => Err(CommandError::MixedTabs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_project::test_support::sample_project;

    #[test]
    fn next_id_follows_the_largest_number() {
        let mut project = sample_project();
        project.tabs.clear();
        assert_eq!(next_tab_id(&project).as_str(), "tab1");
    }

    #[test]
    fn segment_distance_clamps_to_the_ends() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(10.0, 0.0));
        assert!((segment_distance_mm(Point::new(5.0, 3.0), a, b) - 3.0).abs() < 1e-12);
        assert!((segment_distance_mm(Point::new(13.0, 4.0), a, b) - 5.0).abs() < 1e-12);
        assert!((segment_distance_mm(Point::new(1.0, 1.0), a, a) - 2f64.sqrt()).abs() < 1e-12);
    }
}
