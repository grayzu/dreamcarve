// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The commands on a project's models (phase 7 functional spec,
//! capabilities 128 to 132 and 154): models added as `dreamcarve model
//! add` adds them, and one changed as `model set` changes it. Both are
//! `dc_job::model`'s functions, so the window and the CLI write the
//! same project; a changed file is taken (`UpdateModels`, capability
//! 138) and a model pointed at another file (`RelinkModel`, capability
//! 136) as `model update` and `model relink` do it; what is the app's
//! own is the padlock (a locked
//! instance is not sized or moved, capability 58) and the undo step's
//! name.

use dc_job::model::{ContourEdit, ModelEdit, Placed, Update, add, apply_update, edit, relink};
use dc_project::{InstanceId, ModelId, ModelSource, Problem, Project};

use super::Edit;
use super::instances::require_unlocked;
use crate::error::CommandError;
use crate::strings::{StrKey, Strings};

/// `AddModels`: `project` with the models, definitions, instances and
/// group of `placed`.
pub(super) fn add_models(project: &Project, placed: &Placed) -> Result<Project, CommandError> {
    if placed.models.is_empty() {
        return Err(CommandError::NothingToDo);
    }
    Ok(add(project, placed)?)
}

/// `SetModel`: `project` with `change` made to its model `id`. A change
/// to one instance's placing is refused while that instance is locked,
/// and a change that changes nothing is nothing to do.
pub(super) fn set_model(
    project: &Project,
    id: &ModelId,
    change: &ModelEdit,
) -> Result<Project, CommandError> {
    match change {
        ModelEdit::Size { instance, .. }
        | ModelEdit::Top { instance, .. }
        | ModelEdit::Depth { instance, .. }
        | ModelEdit::CentreInThickness { instance }
        | ModelEdit::Contour {
            instance,
            change: ContourEdit::BelowTop { .. },
        } => {
            require_unlocked(project, std::slice::from_ref(instance))?;
        }
        ModelEdit::Contour { .. } => {}
        ModelEdit::Rename { .. }
        | ModelEdit::Units(_)
        | ModelEdit::Up(_)
        | ModelEdit::Flipped(_)
        | ModelEdit::Turn { .. }
        | ModelEdit::Footprint { .. }
        | ModelEdit::Invert
        | ModelEdit::Gamma(_)
        | ModelEdit::Smoothing { .. }
        | ModelEdit::Follow(_) => {}
    }
    let next = edit(project, id, change)?;
    if next == *project {
        return Err(CommandError::NothingToDo);
    }
    Ok(next)
}

/// `UpdateModels`: `project` with `update` made
/// ([`dc_job::model::apply_update`]): every changed model of one file,
/// in one step.
pub(super) fn update_models(project: &Project, update: &Update) -> Result<Project, CommandError> {
    let next = apply_update(project, update)?;
    if next == *project {
        return Err(CommandError::NothingToDo);
    }
    Ok(next)
}

/// `RelinkModel`: `project` with its model `id` pointed at `source`, or
/// at no file.
pub(super) fn relink_model(
    project: &Project,
    id: &ModelId,
    source: Option<&ModelSource>,
) -> Result<Project, CommandError> {
    let next = relink(project, id, source)?;
    if next == *project {
        return Err(CommandError::NothingToDo);
    }
    Ok(next)
}

/// The undo step of `UpdateModels`: *Update model “tray”*, or *Update 2
/// models* when the file changed several.
pub(super) fn update_label(strings: &Strings, update: &Update) -> String {
    match update.changes.as_slice() {
        [change] => strings.fmt(
            StrKey::CommandLabelUpdateModel,
            &[("subject", &one(strings, &change.name))],
        ),
        // A file written again with the same bodies changes what the
        // models record of it and nothing else: named for them.
        [] => strings.fmt(
            StrKey::CommandLabelUpdateModels,
            &[("count", &update.same.len().to_string())],
        ),
        changes => strings.fmt(
            StrKey::CommandLabelUpdateModels,
            &[("count", &changes.len().to_string())],
        ),
    }
}

/// The undo step of `RelinkModel`: *Relink “tray”*, or *Unlink “tray”*
/// when the model is pointed at no file.
pub(super) fn relink_label(
    strings: &Strings,
    before: &Project,
    id: &ModelId,
    source: Option<&ModelSource>,
) -> String {
    let name = before
        .models
        .iter()
        .find(|model| model.id == *id)
        .map_or(id.as_str(), |model| model.name.as_str());
    let key = if source.is_some() {
        StrKey::CommandLabelRelinkModel
    } else {
        StrKey::CommandLabelUnlinkModel
    };
    strings.fmt(key, &[("subject", &one(strings, name))])
}

/// The undo step of `AddModels`: *Add model “relief”*, or *Add 3
/// models* for a file of several bodies.
pub(super) fn add_label(strings: &Strings, placed: &Placed) -> String {
    match placed.models.as_slice() {
        [model] => strings.fmt(
            StrKey::CommandLabelAddModel,
            &[("subject", &one(strings, &model.name))],
        ),
        models => strings.fmt(
            StrKey::CommandLabelAddModels,
            &[("count", &models.len().to_string())],
        ),
    }
}

/// The undo step of `SetModel`, named for what changed and for the
/// model as `before` names it.
pub(super) fn set_label(
    strings: &Strings,
    before: &Project,
    id: &ModelId,
    change: &ModelEdit,
) -> String {
    let name = before
        .models
        .iter()
        .find(|model| model.id == *id)
        .map_or(id.as_str(), |model| model.name.as_str());
    let key = match change {
        ModelEdit::Rename { .. } => StrKey::CommandLabelRename,
        ModelEdit::Size { .. } | ModelEdit::Footprint { .. } => StrKey::CommandLabelResize,
        ModelEdit::Top { .. } => StrKey::CommandLabelModelTop,
        ModelEdit::Units(_) => StrKey::CommandLabelModelUnits,
        ModelEdit::Up(_) => StrKey::CommandLabelModelUp,
        ModelEdit::Flipped(_) => StrKey::CommandLabelModelFlip,
        ModelEdit::Turn { .. } => StrKey::CommandLabelModelTurn,
        ModelEdit::Depth { .. } => StrKey::CommandLabelModelDepth,
        ModelEdit::Invert => StrKey::CommandLabelModelInvert,
        ModelEdit::Gamma(_) => StrKey::CommandLabelModelCurve,
        ModelEdit::Smoothing { .. } => StrKey::CommandLabelModelSmoothing,
        ModelEdit::Follow(_) => StrKey::CommandLabelModelFollow,
        ModelEdit::CentreInThickness { .. } => StrKey::CommandLabelCentreInThickness,
        ModelEdit::Contour { change, .. } => match change {
            ContourEdit::GroupBy(_) => StrKey::CommandLabelModelGroupBy,
            ContourEdit::Margin(_) => StrKey::CommandLabelModelMargin,
            ContourEdit::Rest(_) => StrKey::CommandLabelModelRest,
            ContourEdit::Order(_) | ContourEdit::ReverseOrder => StrKey::CommandLabelModelOrder,
            ContourEdit::Include { include: true, .. } => StrKey::CommandLabelModelInclude,
            ContourEdit::Include { .. } => StrKey::CommandLabelModelExclude,
            ContourEdit::BelowTop { .. } => StrKey::CommandLabelModelHeight,
            ContourEdit::SpaceEvenly => StrKey::CommandLabelModelSpaceEvenly,
        },
    };
    strings.fmt(key, &[("subject", &one(strings, name))])
}

/// `“{name}”`, one named thing as a label's subject.
fn one(strings: &Strings, name: &str) -> String {
    strings.fmt(StrKey::CommandSubjectOne, &[("name", name)])
}

/// What a shape's command asks of a model, after "it cannot", for the
/// refusal ([`refuse_shape_command`]).
pub(super) const fn shape_command(what: Edit) -> &'static str {
    match what {
        Edit::Offset => "be offset",
        Edit::Weld | Edit::Subtract | Edit::Intersect => "be used in a boolean",
        Edit::Join | Edit::JoinEnds | Edit::CloseEnds | Edit::Extend => "be joined to a path",
        Edit::Fillet { .. } | Edit::Chamfer { .. } => "have its corners rounded or cut",
        Edit::Trim => "be trimmed",
        _ => "have its nodes or its sizes edited",
    }
}

/// Refuses a shape's command on a model (functional spec, capability
/// 154): the first of `ids` that places a model, with validation's own
/// problem for a model asked to be a drawn shape. A model's outline is
/// made from the model and from nothing else.
pub(crate) fn refuse_shape_command(
    project: &Project,
    ids: &[InstanceId],
    command: &'static str,
) -> Result<(), CommandError> {
    match model_among(project, ids, command) {
        Some(problem) => Err(CommandError::ModelShape(Box::new(problem))),
        None => Ok(()),
    }
}

/// The problem of the first of `ids` that places a model, were it asked
/// to `command`.
pub(crate) fn model_among(
    project: &Project,
    ids: &[InstanceId],
    command: &'static str,
) -> Option<Problem> {
    ids.iter().find_map(|id| {
        let instance = project.instances.iter().find(|i| i.id == *id)?;
        let definition = project.definitions.get(&instance.definition)?;
        definition.model.as_ref()?;
        Some(Problem::ModelInShapeCommand {
            definition: definition.id.clone(),
            name: instance.name.clone(),
            command,
        })
    })
}
