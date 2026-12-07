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

use dc_geometry::{GeometryError, Transform};
use dc_project::{
    DefinitionId, Face, FeatureDefinition, FeatureInstance, Flip, Group, GroupId, InstanceId,
    ModelTab, Operation, OperationId, Project, Shape, Sides, TabId, ToolId, ToolKind,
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
    /// The project is cut from one side, where a model has no tabs of its
    /// own: a Profile's tabs hold it.
    OneSided,
    /// The instance places a drawn shape, not a model.
    NotAModel {
        /// The instance's name.
        name: String,
    },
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
}

impl std::fmt::Display for ModelTabRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OneSided => f.write_str(
                "a model's tab is for a project cut from two sides: set Sides to Two on the Stock step, or give the Profile that cuts the part out tabs",
            ),
            Self::NotAModel { name } => write!(
                f,
                "“{name}” is a drawn shape, not a model: its tabs are a Profile's"
            ),
            Self::NoOutline { name, profile } => {
                write!(f, "“{name}” has no outline {profile}")
            }
            Self::OnHole { name } => write!(
                f,
                "that is the edge of a hole in “{name}”: a model's tab stands on its outer edge, where the cut round it is"
            ),
        }
    }
}

/// What keeps `project` two-sided, when something does (capability 155):
/// an operation on the bottom side or with a *Past the edge line* that
/// is not 0, then a Profile's tab on the bottom side, then a tab on a
/// model.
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
        .or_else(|| (!project.model_tabs.is_empty()).then_some(KeepsTwoSides::ModelTab))
}

/// `project` cut from `sides` (capability 155): one side, or two and how
/// the stock is turned over.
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
    let mut next = project.clone();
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
/// instance of a model. Its sizes are checked as numbers only: a width
/// or a thickness that is no size, or a thickness above the stock's, is
/// stored and said by validation's `model_tab_size`.
///
/// # Errors
///
/// [`SideEditError::InvalidValue`] for a number that is not finite;
/// [`SideEditError::UnknownInstance`] and
/// [`SideEditError::UnknownDefinition`] for what the project has not;
/// [`SideEditError::ModelTab`] for a one-sided project, a drawn shape,
/// an outline the model has not, or the edge of a hole.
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
    if definition.model.is_none() {
        return Err(SideEditError::ModelTab(ModelTabRefusal::NotAModel { name }));
    }
    if definition.profiles.get(tab.profile).is_none() {
        return Err(SideEditError::ModelTab(ModelTabRefusal::NoOutline {
            name,
            profile: tab.profile,
        }));
    }
    if definition.is_hole(tab.profile) {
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
    drill.depth_mm = Some(thickness_mm);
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
