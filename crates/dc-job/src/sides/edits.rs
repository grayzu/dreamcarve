// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The changes that make a project two-sided and arrange its sides
//! (`docs/specs/phase-7/two-sided.md`, capabilities 155, 159, 160 and
//! 163): how many sides and the turn, an operation moved to a side,
//! alignment holes and their Drill, and a model's tabs. Each is the one
//! definition the window's commands (`dc_app::Command::SetSides`,
//! `MoveOperationToSide`, `AddAlignmentHoles`, `AddModelTab`,
//! `UpdateModelTabs`) and the command line (`dreamcarve sides`, `tabs
//! add`) both call, so the two cannot differ: each takes a project and
//! returns the project changed, or why not ([`SideEditError`], whose
//! words are the window's).

use dc_geometry::{GeometryError, Polyline, Transform};
use dc_project::Depth;
use dc_project::{
    DefinitionId, Face, FeatureDefinition, FeatureInstance, Flip, Group, GroupId, InstanceId,
    ModelShape, ModelTab, Operation, OperationId, PlacedTab, Project, Shape, Sides, TabId,
    TabShape, ToolId, ToolKind,
};

use crate::error::JobError;

/// The flip a project switched to two sides starts with (functional
/// open question 1): left to right, as the reference job is set up.
pub const DEFAULT_FLIP: Flip = Flip::LeftToRight;

/// The diameter alignment holes take when none is given, mm: a quarter
/// inch, a common dowel, when no Drill's tool says one.
pub const DEFAULT_HOLE_MM: f64 = 6.35;

/// Why a change of a project's sides was refused. Each says it in the
/// window's words (`dc_app::CommandError`, which wraps it variant for
/// variant).
#[derive(Debug, thiserror::Error)]
pub enum SideEditError {
    /// The project is so already.
    #[error("nothing to change")]
    NothingToDo,
    /// Back to one side while something of the project has a meaning
    /// only with two (capability 155): nothing is deleted silently.
    #[error("{0}")]
    KeepsTwoSides(KeepsTwoSides),
    /// An operation was to move to a side of a project that has one.
    #[error("the project has one side: set Sides to Two on the Stock step first")]
    OneSided,
    /// The project has no operation with this id.
    #[error("the project has no operation `{id}`")]
    UnknownOperation {
        /// The id that was named.
        id: OperationId,
    },
    /// An operation with a twin cannot move to the other side: both would
    /// be on one side (twins-and-through capability 192).
    #[error("it is linked to `{twin}` on the {side} side: unlink it first")]
    Twinned {
        /// Its twin's name.
        twin: String,
        /// Its twin's side.
        side: &'static str,
    },
    /// The project has no instance with this id.
    #[error("the project has no shape `{id}`")]
    UnknownInstance {
        /// The id that was named.
        id: InstanceId,
    },
    /// An instance names a definition the project does not have.
    #[error("shape `{instance}` has no definition `{definition}`")]
    UnknownDefinition {
        /// The instance.
        instance: InstanceId,
        /// The definition it names.
        definition: DefinitionId,
    },
    /// The project has no tab with this id.
    #[error("the project has no tab `{id}`")]
    UnknownTab {
        /// The id that was named.
        id: TabId,
    },
    /// Something was added under an id the project already uses.
    #[error("the project already has {kind} `{id}`")]
    DuplicateId {
        /// What was added: "an operation", "a tab".
        kind: &'static str,
        /// The id.
        id: String,
    },
    /// A number that cannot be stored: not finite.
    #[error("`{field}` cannot be {value}")]
    InvalidValue {
        /// The field, as the file names it.
        field: &'static str,
        /// The value.
        value: f64,
    },
    /// A model's tab cannot stand where it was asked (capability 163).
    #[error("{0}")]
    ModelTab(ModelTabRefusal),
    /// A hole's outline cannot be placed.
    #[error(transparent)]
    Geometry(#[from] GeometryError),
    /// What the pipeline refuses: no room for alignment holes, a
    /// diameter that is no length, one side, no thickness.
    #[error(transparent)]
    Job(#[from] JobError),
}

/// What keeps a project two-sided (capability 155): the states
/// validation's `bottom_side_in_one_sided` names in a file, in its
/// order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeepsTwoSides {
    /// An operation is on the bottom side.
    BottomOperation {
        /// Its name.
        name: String,
    },
    /// A surface operation's *Past the edge line* is not 0.
    PastEdge {
        /// Its name.
        name: String,
    },
    /// A Profile's tab is on the bottom side.
    BottomTab,
    /// A model has a tab.
    ModelTab,
}

impl std::fmt::Display for KeepsTwoSides {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BottomOperation { name } => write!(
                f,
                "“{name}” is on the bottom side: move it to the top side, or delete it"
            ),
            Self::PastEdge { name } => write!(
                f,
                "“{name}” has Past the edge line set, which only two sides read: set it to 0"
            ),
            Self::BottomTab => f.write_str("a tab is on the bottom side: delete it"),
            Self::ModelTab => {
                f.write_str("a model has tabs, which only two sides leave: delete them")
            }
        }
    }
}

/// Why a model's tab cannot stand where it was asked (capability 163):
/// [`SideEditError::ModelTab`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelTabRefusal {
    /// The project is cut from one side, where a part has no tabs of its
    /// own: a Profile's tabs hold it.
    OneSided,
    /// The instance's definition has no such outline.
    NoOutline {
        /// The instance's name.
        name: String,
        /// The outline asked for.
        profile: usize,
    },
    /// The outline is the edge of a hole in the model.
    OnHole {
        /// The instance's name.
        name: String,
    },
    /// Tabs spaced evenly round a heightmap, which has no edge line to
    /// stand a tab on.
    Heightmap {
        /// The instance's name.
        name: String,
    },
    /// A count of tabs to space evenly that is not a whole number, 1 or
    /// more.
    Count,
    /// Tabs spaced evenly round an outline too short for them: together
    /// they would cover more than half of it, as a Profile's request is
    /// held to, or stand nearer each other than a hold
    /// ([`dc_cam::surface::HOLD_LEAST_MM`]).
    TooShort {
        /// The instance's name.
        name: String,
        /// The tabs asked for.
        count: u32,
        /// The most that fit.
        most: u32,
    },
}

impl std::fmt::Display for ModelTabRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OneSided => f.write_str(
                "this tab is for a project cut from two sides: set Sides to Two on the Stock step, or give the Profile that cuts the part out tabs",
            ),
            Self::NoOutline { name, profile } => {
                write!(f, "“{name}” has no outline {profile}")
            }
            Self::OnHole { name } => write!(
                f,
                "that is the edge of a hole in “{name}”: a model's tab stands on its outer edge, where the cut round it is"
            ),
            Self::Heightmap { name } => write!(
                f,
                "“{name}” is a heightmap, which has no edge line: it cannot carry model tabs"
            ),
            Self::Count => f.write_str("type a whole number of tabs, 1 or more"),
            Self::TooShort { name, count, most } => match most {
                0 => write!(
                    f,
                    "the outline of “{name}” is too short for a tab this wide: narrow the tabs, or place one with the Tab tool"
                ),
                _ => write!(
                    f,
                    "the outline of “{name}” is too short for {count} tabs this wide: they would cover more than half of it. {most} fit"
                ),
            },
        }
    }
}

/// What keeps `project` two-sided, when something does (capability 155):
/// an operation on the bottom side or with a *Past the edge line* that
/// is not 0, then a Profile's tab on the bottom side, then a tab on a
/// model. A drawn shape's tab does not: it turns back into a Profile's
/// ([`set_sides`]).
#[must_use]
pub fn keeps_two_sides(project: &Project) -> Option<KeepsTwoSides> {
    let operation = project.operations.iter().find_map(|op| {
        if op.face() == Face::Bottom {
            return Some(KeepsTwoSides::BottomOperation {
                name: op.name().to_owned(),
            });
        }
        op.past_edge_mm()
            .filter(|past_mm| past_mm.abs() > dc_geometry::EPS_MM)
            .map(|_| KeepsTwoSides::PastEdge {
                name: op.name().to_owned(),
            })
    });
    operation
        .or_else(|| {
            project
                .tabs
                .iter()
                .any(|tab| tab.face == Face::Bottom)
                .then_some(KeepsTwoSides::BottomTab)
        })
        .or_else(|| {
            // A drawn shape's tab turns back into a Profile's
            // (twins-and-through capability 236); a model's has no
            // meaning with one side.
            project
                .model_tabs
                .iter()
                .any(|tab| !project.is_drawn_shape(&tab.instance))
                .then_some(KeepsTwoSides::ModelTab)
        })
}

/// `project` cut from `sides` (capability 155): one side, or two and how
/// the stock is turned over.
///
/// The tabs of drawn shapes follow (twins-and-through capability 236,
/// the maintainer's decision of 2026-12-13). Turned to two sides, each
/// Profile tab on a drawn shape becomes the shape's two-sided tab, as
/// thick as its height ([`Project::tabs_made_two_sided`]); a Profile's
/// tab request is kept as it is, and validation says so
/// (`tab_request_two_sided`, with *Place them*), so turning back gives
/// the project as it was. Turned back to one side, each becomes a top
/// Profile tab as high as it is thick ([`Project::tabs_made_one_sided`]).
/// A change of the flip alone changes no tab.
///
/// # Errors
///
/// [`SideEditError::NothingToDo`] when the project is so already;
/// [`SideEditError::KeepsTwoSides`] for one side while
/// [`keeps_two_sides`] names something.
pub fn set_sides(project: &Project, sides: Sides) -> Result<Project, SideEditError> {
    if project.stock.sides == sides {
        return Err(SideEditError::NothingToDo);
    }
    if sides.is_one()
        && let Some(kept) = keeps_two_sides(project)
    {
        return Err(SideEditError::KeepsTwoSides(kept));
    }
    let mut next = if sides.is_one() {
        project.tabs_made_one_sided().0
    } else if project.stock.sides.is_one() {
        project.tabs_made_two_sided().0
    } else {
        project.clone()
    };
    next.stock.sides = sides;
    Ok(next)
}

/// Operation `id` on side `face` of a two-sided project, every other
/// setting as it was (capability 160, acceptance 195). A Profile takes
/// the placed tabs it alone cut round with it: those on its targets and
/// on the side it leaves that no other Profile of that side targets,
/// which would otherwise stand on a side where nothing crosses them.
///
/// # Errors
///
/// [`SideEditError::UnknownOperation`], [`SideEditError::OneSided`], and
/// [`SideEditError::NothingToDo`] for an operation on that side already.
pub fn move_to_side(
    project: &Project,
    id: &OperationId,
    face: Face,
) -> Result<Project, SideEditError> {
    let unknown = || SideEditError::UnknownOperation { id: id.clone() };
    let at = project
        .operations
        .iter()
        .position(|op| op.id() == id)
        .ok_or_else(unknown)?;
    if !project.stock.sides.is_two() {
        return Err(SideEditError::OneSided);
    }
    let operation = project.operations.get(at).ok_or_else(unknown)?;
    let from = operation.face();
    if from == face {
        return Err(SideEditError::NothingToDo);
    }
    // A twin moved would put both on one side (twins-and-through 192).
    if let Some(twin) = operation.twin() {
        let other = project.operations.iter().find(|o| o.id() == twin);
        return Err(SideEditError::Twinned {
            twin: other.map_or_else(|| twin.as_str().to_owned(), |o| o.name().to_owned()),
            side: other.map_or(face, Operation::face).as_str(),
        });
    }
    let mut next = project.clone();
    if matches!(operation, Operation::Profile(_)) {
        let shared = |instance: &InstanceId| {
            project.operations.iter().any(|other| {
                other.id() != id
                    && other.face() == from
                    && matches!(other, Operation::Profile(_))
                    && other.targets().contains(instance)
            })
        };
        for tab in &mut next.tabs {
            if tab.face == from
                && operation.targets().contains(&tab.instance)
                && !shared(&tab.instance)
            {
                tab.face = face;
            }
        }
    }
    if let Some(slot) = next.operations.get_mut(at) {
        *slot = operation.clone().with_face(face);
    }
    Ok(next)
}

/// `<prefix><n>`, one past the highest `n` any of `taken` has with that
/// prefix, or `<prefix>1`: every id handed out after it is free.
#[must_use]
pub fn next_free_id(taken: &[&str], prefix: &str) -> String {
    let highest = taken
        .iter()
        .filter_map(|id| id.strip_prefix(prefix)?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", highest.saturating_add(1))
}

/// The next free tab id, `tab<n>`, in the one id space of both lists of
/// tabs: one more than the largest `n` the project uses, as `tabs place`
/// numbers them.
#[must_use]
pub fn next_tab_id(project: &Project) -> TabId {
    let taken: Vec<&str> = project.tab_ids().map(TabId::as_str).collect();
    TabId::new(next_free_id(&taken, "tab"))
}

/// Whether `tab` can be stored in `project`: its numbers finite, the
/// project cut from two sides, and the tab on the outer edge of an
/// instance of a model, or on any outline of a drawn shape, a hole's
/// edge too (twins-and-through capability 233). Its sizes are checked as
/// numbers only: a width or a thickness that is no size, or a thickness
/// above the stock's, is stored and said by validation's
/// `model_tab_size`.
///
/// # Errors
///
/// [`SideEditError::InvalidValue`] for a number that is not finite;
/// [`SideEditError::UnknownInstance`] and
/// [`SideEditError::UnknownDefinition`] for what the project has not;
/// [`SideEditError::ModelTab`] for a one-sided project, an outline the
/// shape has not, or the edge of a hole in a model.
pub fn check_model_tab(project: &Project, tab: &ModelTab) -> Result<(), SideEditError> {
    for (field, value) in [
        ("model_tabs[].x_mm", tab.x_mm),
        ("model_tabs[].y_mm", tab.y_mm),
        ("model_tabs[].width_mm", tab.width_mm),
        ("model_tabs[].thickness_mm", tab.thickness_mm),
    ] {
        if !value.is_finite() {
            return Err(SideEditError::InvalidValue { field, value });
        }
    }
    if !project.stock.sides.is_two() {
        return Err(SideEditError::ModelTab(ModelTabRefusal::OneSided));
    }
    let instance = project
        .instances
        .iter()
        .find(|i| i.id == tab.instance)
        .ok_or_else(|| SideEditError::UnknownInstance {
            id: tab.instance.clone(),
        })?;
    let definition = project
        .definitions
        .get(&instance.definition)
        .ok_or_else(|| SideEditError::UnknownDefinition {
            instance: instance.id.clone(),
            definition: instance.definition.clone(),
        })?;
    let name = instance.name.clone();
    if definition.profiles.get(tab.profile).is_none() {
        return Err(SideEditError::ModelTab(ModelTabRefusal::NoOutline {
            name,
            profile: tab.profile,
        }));
    }
    if definition.model.is_some() && definition.is_hole(tab.profile) {
        return Err(SideEditError::ModelTab(ModelTabRefusal::OnHole { name }));
    }
    Ok(())
}

/// `project` with the model tab `tab` added (capability 163), under an
/// id neither list of tabs has.
///
/// # Errors
///
/// [`SideEditError::DuplicateId`] for an id either list has, then what
/// [`check_model_tab`] refuses.
pub fn add_model_tab(project: &Project, tab: &ModelTab) -> Result<Project, SideEditError> {
    if project.tab_ids().any(|id| *id == tab.id) {
        return Err(SideEditError::DuplicateId {
            kind: "a tab",
            id: tab.id.as_str().to_owned(),
        });
    }
    check_model_tab(project, tab)?;
    let mut next = project.clone();
    next.model_tabs.push(tab.clone());
    Ok(next)
}

/// Whether `count` tabs `width_mm` wide fit evenly round an outline
/// `outline_mm` long: together they cover at most half of it, as a
/// Profile's request is held to (`dc_cam::tabs`), and the gap between
/// two of them is a hold's length or more
/// ([`dc_cam::surface::HOLD_LEAST_MM`]: nearer, the never-loose check
/// counts them as one place).
fn fits(count: u32, width_mm: f64, outline_mm: f64) -> bool {
    let n = f64::from(count);
    count > 0
        && n * width_mm <= outline_mm / 2.0 + dc_geometry::EPS_MM
        && outline_mm / n - width_mm >= dc_cam::surface::HOLD_LEAST_MM - dc_geometry::EPS_MM
}

/// The model tabs *Add evenly* puts round instance `instance` of a
/// model in a two-sided project (capability 163; the maintainer's
/// report of 2026-12-09): on each outer outline of its definition (one
/// that is closed and not a hole's edge), `count` tabs `width_mm` wide
/// and `thickness_mm` thick spaced equally by length round the outline
/// as it is placed, `L / count` apart from `L / (2 count)` past its
/// first point, as a Profile's count request lays them
/// (`dc_cam::tabs::tab_centres_mm`). Each stands at the point of its
/// outline there, in definition space. Ids are `tab<n>` after every
/// tab `project` has. No tab is moved off a corner: a model's outline is
/// its silhouette, and a model tab is no bit's path.
///
/// On a drawn shape (twins-and-through capability 235) the tabs are laid
/// as the first enabled Profile that cuts it lays a count request, along
/// its tool path and off corners, each at the outline's point nearest;
/// with no such Profile they are spaced equally as on a model. All are
/// [`TabShape::Rect`]: the caller sets another shape.
///
/// # Errors
///
/// [`SideEditError::InvalidValue`] for a size that is not finite;
/// [`SideEditError::UnknownInstance`] and
/// [`SideEditError::UnknownDefinition`] for what the project has not;
/// [`SideEditError::ModelTab`] for a one-sided project, a heightmap, a
/// count of 0, a part with no outer outline, or an outline too short
/// for the tabs ([`ModelTabRefusal::TooShort`], with how many fit).
pub fn model_tabs_evenly(
    project: &Project,
    instance: &InstanceId,
    count: u32,
    width_mm: f64,
    thickness_mm: f64,
) -> Result<Vec<ModelTab>, SideEditError> {
    for (field, value) in [
        ("model_tabs[].width_mm", width_mm),
        ("model_tabs[].thickness_mm", thickness_mm),
    ] {
        if !value.is_finite() {
            return Err(SideEditError::InvalidValue { field, value });
        }
    }
    if !project.stock.sides.is_two() {
        return Err(SideEditError::ModelTab(ModelTabRefusal::OneSided));
    }
    let placed = project
        .instances
        .iter()
        .find(|i| i.id == *instance)
        .ok_or_else(|| SideEditError::UnknownInstance {
            id: instance.clone(),
        })?;
    let definition = project.definitions.get(&placed.definition).ok_or_else(|| {
        SideEditError::UnknownDefinition {
            instance: placed.id.clone(),
            definition: placed.definition.clone(),
        }
    })?;
    let name = placed.name.clone();
    if let Some(model) = definition.model.as_ref()
        && project.models.iter().any(|m| {
            m.id == *model && matches!(m.shape, ModelShape::Heightmap(_) | ModelShape::Contour(_))
        })
    {
        return Err(SideEditError::ModelTab(ModelTabRefusal::Heightmap { name }));
    }
    if count == 0 {
        return Err(SideEditError::ModelTab(ModelTabRefusal::Count));
    }
    let outer: Vec<usize> = (0..definition.profiles.len())
        .filter(|&k| {
            definition.profiles.get(k).is_some_and(Polyline::is_closed) && !definition.is_hole(k)
        })
        .collect();
    let inverse = placed.transform.inverse();
    let (Some(inverse), false) = (inverse, outer.is_empty()) else {
        return Err(SideEditError::ModelTab(ModelTabRefusal::NoOutline {
            name,
            profile: 0,
        }));
    };
    let mut number = next_tab_id(project)
        .as_str()
        .strip_prefix("tab")
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(1);
    // A drawn shape's tabs are laid where the Profile that cuts it would
    // lay a count request: along its tool path, off corners
    // (twins-and-through capability 235).
    if definition.model.is_none()
        && let Some(laid) =
            laid_by_profile(project, instance, &outer, count, (width_mm, thickness_mm))?
    {
        return Ok(laid
            .into_iter()
            .map(|(profile, at)| {
                let tab = ModelTab {
                    id: TabId::new(format!("tab{number}")),
                    instance: instance.clone(),
                    profile,
                    x_mm: at.x,
                    y_mm: at.y,
                    width_mm,
                    thickness_mm,
                    shape: TabShape::Rect,
                };
                number = number.saturating_add(1);
                tab
            })
            .collect());
    }
    let mut tabs = Vec::new();
    for k in outer {
        let Some(outline) = definition.profiles.get(k) else {
            continue;
        };
        let on_stock = placed.transform.apply_polyline(outline)?;
        let length_mm = on_stock.length_mm();
        if !fits(count, width_mm, length_mm) {
            let most = (1..count)
                .rev()
                .find(|&n| fits(n, width_mm, length_mm))
                .unwrap_or(0);
            return Err(SideEditError::ModelTab(ModelTabRefusal::TooShort {
                name,
                count,
                most,
            }));
        }
        let n = f64::from(count);
        for i in 0..count {
            let along_mm = length_mm * (2.0 * f64::from(i) + 1.0) / (2.0 * n);
            let Some((at, _)) = on_stock.point_at(along_mm) else {
                continue;
            };
            let Some(near) = dc_geometry::nearest_point(outline, inverse.apply(at)) else {
                continue;
            };
            tabs.push(ModelTab {
                id: TabId::new(format!("tab{number}")),
                instance: instance.clone(),
                profile: k,
                x_mm: near.point.x,
                y_mm: near.point.y,
                width_mm,
                thickness_mm,
                shape: TabShape::Rect,
            });
            number = number.saturating_add(1);
        }
    }
    Ok(tabs)
}

/// Where the first enabled Profile that cuts drawn shape `instance`
/// lays `count` tabs of `(width_mm, thickness_mm)` on each of its `outer` outlines, as
/// it lays a count request (off corners, none on a hole), each as the
/// outline and the point of it nearest, in the shape's own coordinates,
/// in the order it lays them. `None` when no enabled Profile cuts it, or
/// the one that does cannot be laid out, so the tabs are spaced equally
/// round the outline instead.
///
/// # Errors
///
/// [`SideEditError::ModelTab`] with [`ModelTabRefusal::TooShort`] when
/// an outline's path is too short for `count`, with how many it takes,
/// and with [`ModelTabRefusal::Count`] for a count over 255.
fn laid_by_profile(
    project: &Project,
    instance: &InstanceId,
    outer: &[usize],
    count: u32,
    (width_mm, thickness_mm): (f64, f64),
) -> Result<Option<Vec<(usize, dc_geometry::Point)>>, SideEditError> {
    let Some(profile) = project.operations.iter().find_map(|op| match op {
        Operation::Profile(p) if p.enabled && p.targets.contains(instance) => Some(p),
        _ => None,
    }) else {
        return Ok(None);
    };
    let count_u8 =
        u8::try_from(count).map_err(|_| SideEditError::ModelTab(ModelTabRefusal::Count))?;
    let spec = dc_project::TabSpec {
        placement: dc_project::TabPlacement::Count { count: count_u8 },
        width_mm,
        // Where the tabs go does not read it; `tabs place` passes the
        // thickness too, so the two lay the same tabs.
        height_mm: thickness_mm,
        shape: TabShape::Rect,
        on_holes: false,
        avoid_corners: true,
    };
    let Ok(placement) = dc_cam::placed_tabs::place(project, &profile.id, &spec) else {
        return Ok(None);
    };
    let (Some(placed), Some(definition)) = (
        project.instances.iter().find(|i| i.id == *instance),
        project
            .instances
            .iter()
            .find(|i| i.id == *instance)
            .and_then(|i| project.definitions.get(&i.definition)),
    ) else {
        return Ok(None);
    };
    let mut laid = Vec::new();
    for &k in outer {
        let Some(outline) = definition.profiles.get(k) else {
            continue;
        };
        let on: Vec<dc_geometry::Point> = placement
            .tabs
            .iter()
            .filter(|t| t.instance == *instance && t.profile == k)
            .map(|t| on_outline(outline, t))
            .collect();
        let got = u32::try_from(on.len()).unwrap_or(u32::MAX);
        if got < count {
            return Err(SideEditError::ModelTab(ModelTabRefusal::TooShort {
                name: placed.name.clone(),
                count,
                most: got,
            }));
        }
        laid.extend(on.into_iter().map(|at| (k, at)));
    }
    Ok(Some(laid))
}

/// `project` with the model tabs of instance `instance` replaced by
/// `tabs`, all of them on it: *Add evenly* and *Clear tabs* in a model's
/// Properties (capability 163). Each is checked as [`add_model_tab`]
/// checks one, against the project without the instance's old tabs.
///
/// # Errors
///
/// [`SideEditError::UnknownInstance`] for an instance the project has
/// not; [`SideEditError::NothingToDo`] when the instance has these tabs
/// already, or a tab is on another instance;
/// [`SideEditError::DuplicateId`] for an id another tab has, or two of
/// `tabs` share; then what [`check_model_tab`] refuses.
pub fn set_model_tabs(
    project: &Project,
    instance: &InstanceId,
    tabs: &[ModelTab],
) -> Result<Project, SideEditError> {
    if !project.instances.iter().any(|i| i.id == *instance) {
        return Err(SideEditError::UnknownInstance {
            id: instance.clone(),
        });
    }
    if tabs.iter().any(|t| t.instance != *instance) {
        return Err(SideEditError::NothingToDo);
    }
    let mut next = project.clone();
    next.model_tabs.retain(|t| t.instance != *instance);
    for (k, tab) in tabs.iter().enumerate() {
        let twice = tabs.iter().skip(k + 1).any(|t| t.id == tab.id);
        if twice || next.tab_ids().any(|id| *id == tab.id) {
            return Err(SideEditError::DuplicateId {
                kind: "a tab",
                id: tab.id.as_str().to_owned(),
            });
        }
        check_model_tab(project, tab)?;
    }
    next.model_tabs.extend(tabs.iter().cloned());
    if next.model_tabs == project.model_tabs {
        return Err(SideEditError::NothingToDo);
    }
    Ok(next)
}

/// Profile tabs `placed` (as `dc_cam::placed_tabs::place` lays them,
/// on a Profile's tool path) as the two-sided tabs of their drawn shapes
/// (twins-and-through capability 237): each with its id, width and
/// shape, `thickness_mm` thick, at the point of its outline nearest
/// it. `tabs place` in a two-sided project is this.
#[must_use]
pub fn as_shape_tabs(project: &Project, placed: &[PlacedTab], thickness_mm: f64) -> Vec<ModelTab> {
    placed
        .iter()
        .map(|tab| {
            let outline = project
                .instances
                .iter()
                .find(|i| i.id == tab.instance)
                .and_then(|i| project.definitions.get(&i.definition))
                .and_then(|d| d.profiles.get(tab.profile));
            let at = outline.map_or(dc_geometry::Point::new(tab.x_mm, tab.y_mm), |outline| {
                on_outline(outline, tab)
            });
            ModelTab {
                x_mm: at.x,
                y_mm: at.y,
                ..ModelTab::from_placed(tab, thickness_mm)
            }
        })
        .collect()
}

/// The point of `outline`, definition space, nearest `tab`'s; the tab's
/// own where the outline has none.
fn on_outline(outline: &Polyline, tab: &PlacedTab) -> dc_geometry::Point {
    let at = dc_geometry::Point::new(tab.x_mm, tab.y_mm);
    dc_geometry::nearest_point(outline, at).map_or(at, |near| near.point)
}

/// The tool a new Drill takes, as the Add menu gives it: the project's
/// first end mill or drill, `None` when it has neither.
#[must_use]
pub fn drill_tool(project: &Project) -> Option<ToolId> {
    project
        .tools
        .iter()
        .find(|t| matches!(t.cutter, ToolKind::EndMill | ToolKind::Drill))
        .map(|t| t.id.clone())
}

/// The diameter alignment holes are offered before one is given, mm:
/// that of the tool a new Drill would have ([`drill_tool`]), else
/// [`DEFAULT_HOLE_MM`].
#[must_use]
pub fn hole_diameter_mm(project: &Project) -> f64 {
    drill_tool(project)
        .and_then(|id| project.tools.iter().find(|tool| tool.id == id))
        .map(|tool| tool.diameter_mm)
        .filter(|mm| mm.is_finite() && *mm > 0.0)
        .unwrap_or(DEFAULT_HOLE_MM)
}

/// `project` with alignment holes of `diameter_mm` (capability 159;
/// design, "Alignment holes", step 4): the circles where
/// [`super::alignment_holes`] puts them, in a new group `group`, each
/// named `hole` and the least number no shape has, as a drawn shape is;
/// and `drill` naming them, on the top side, its depth the stock's
/// thickness (a through cut, so it goes its own through-cut allowance
/// below the stock bottom and no more: S2). It goes after the top
/// side's last operation, so the list reads in the order the job is cut.
/// Ids are the next free `g<n>`, `d<n>` and `i<n>`.
///
/// # Errors
///
/// What [`super::alignment_holes`] refuses (one side, no thickness, a
/// diameter that is no length, no room), [`SideEditError::NothingToDo`]
/// for a `drill` that is not a Drill or a group name that is empty,
/// [`SideEditError::DuplicateId`] for a Drill under an id the project
/// has, and [`SideEditError::Geometry`] for a hole that cannot be
/// placed.
pub fn add_alignment_holes(
    project: &Project,
    diameter_mm: f64,
    group: &str,
    hole: &str,
    drill: &Operation,
) -> Result<Project, SideEditError> {
    let holes = super::alignment_holes(project, diameter_mm)?;
    let thickness_mm = project
        .stock
        .thickness_mm
        .ok_or(JobError::ModelNeedsThickness)?;
    let Operation::Drill(drill) = drill else {
        return Err(SideEditError::NothingToDo);
    };
    if project.operations.iter().any(|op| op.id() == &drill.id) {
        return Err(SideEditError::DuplicateId {
            kind: "an operation",
            id: drill.id.as_str().to_owned(),
        });
    }
    let circle = Shape::Circle { diameter_mm };
    let profiles = circle
        .outline(project.flatten_tolerance_mm)
        .and_then(Result::ok)
        .ok_or(SideEditError::NothingToDo)?;
    let group = group.trim();
    if group.is_empty() {
        return Err(SideEditError::NothingToDo);
    }
    let mut next = project.clone();
    let taken: Vec<&str> = next.groups.iter().map(|g| g.id.as_str()).collect();
    let filed = GroupId::new(next_free_id(&taken, "g"));
    next.groups.push(Group {
        id: filed.clone(),
        name: group.to_owned(),
        together: false,
    });
    let mut targets = Vec::new();
    for centre in holes.centres() {
        // The least number no shape has, as a drawn shape's name is.
        let name = (1u32..)
            .map(|n| format!("{hole} {n}"))
            .find(|name| !next.instances.iter().any(|i| &i.name == name))
            .unwrap_or_else(|| hole.to_owned());
        let transform = Transform::translate(centre.x, centre.y);
        for profile in &profiles {
            transform.apply_polyline(profile)?;
        }
        let definitions: Vec<&str> = next.definitions.keys().map(DefinitionId::as_str).collect();
        let definition = DefinitionId::new(next_free_id(&definitions, "d"));
        let instances: Vec<&str> = next.instances.iter().map(|i| i.id.as_str()).collect();
        let instance = InstanceId::new(next_free_id(&instances, "i"));
        next.definitions.insert(
            definition.clone(),
            FeatureDefinition {
                id: definition.clone(),
                name: name.clone(),
                shape: Some(circle.clone()),
                profiles: profiles.clone(),
                model: None,
            },
        );
        next.instances.push(FeatureInstance {
            id: instance.clone(),
            definition,
            transform,
            name,
            visible: true,
            locked: false,
            construction: false,
            group: Some(filed.clone()),
            z_top_mm: None,
            z_bottom_mm: None,
        });
        targets.push(instance);
    }
    let mut drill = drill.clone();
    drill.targets = targets;
    drill.depth = Some(Depth::Mm(thickness_mm));
    drill.face = Face::Top;
    drill.enabled = true;
    let at = next
        .operations
        .iter()
        .rposition(|op| op.face() == Face::Top)
        .map_or(0, |last| last + 1);
    next.operations.insert(at, Operation::Drill(drill));
    Ok(next)
}
