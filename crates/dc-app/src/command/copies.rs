// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/store/helpers/featureDefinitions.ts
//   src/store/helpers/copyFeatures.ts
//   src/store/helpers/nestApply.ts

//! The commands that make copies (functional spec, capability 98; phase
//! 6, capability 127a): **Make Unique**, which gives a linked copy a
//! definition of its own; the copies an Alt-drag, an array and a kept
//! mirror place; and **Paste**. Every copy is made by [`place_copy`]: it
//! is a linked copy or has a definition of its own, as the Linked Copies
//! option says ([`CopyLink`]), and it is cut by every operation that cuts
//! its source and has its source's tabs ([`carry`]).
//!
//! Where it leaves PureCutCNC: a definition's id is the next free
//! `d<n>`, as a drawn shape's is, not `def-clone-<n>`. Upstream's copy
//! mode is the project's (`copyMode`); here it is the app's option, and
//! it governs a paste only within the project the shapes were copied
//! from. Upstream joins a copy to its source's operations when nesting
//! (`nestApply.ts`: "Every copy joins each operation that targets its
//! source"), appended after the targets there are; here every kind of
//! copy does, and takes its source's tabs, which upstream keeps as
//! rectangles on the stock rather than on a shape.

use dc_geometry::Transform;
use dc_job::JobError;
use dc_project::{
    DefinitionId, FeatureInstance, InstanceId, Model, ModelId, ModelTab, Operation, OperationId,
    PlacedTab, Project, round_length_mm,
};

use super::CopyLink;
use super::instances::{copy_name, find, next_free_id, require_all};
use crate::clipboard::{Clip, ClipModel};
use crate::error::CommandError;

/// `MakeUnique`: each of `ids` that shares its definition with another
/// instance gets a copy of the definition under the next free id, and
/// lies where it lay (`makeUnique`). The ids are taken in order, so of
/// every copy of one shape the last keeps the definition they shared.
/// What cuts it and its tabs stay with it (phase 6, capability 127a).
/// Refused when none is a linked copy.
pub(super) fn make_unique(project: &Project, ids: &[InstanceId]) -> Result<Project, CommandError> {
    if ids.is_empty() {
        return Err(CommandError::NothingSelected);
    }
    require_all(project, ids)?;
    let mut next = project.clone();
    let mut changed = false;
    for id in ids {
        let shared = find(&next, id)?.definition.clone();
        let linked = next
            .instances
            .iter()
            .any(|other| other.id != *id && other.definition == shared);
        if !linked {
            continue;
        }
        let own = own_definition(&mut next, id, &shared)?;
        if let Some(instance) = next.instances.iter_mut().find(|i| i.id == *id) {
            instance.definition = own;
        }
        changed = true;
    }
    if changed {
        Ok(next)
    } else {
        Err(CommandError::NotLinked)
    }
}

/// A copy of definition `shared` in `project` under the next free `d<n>`,
/// its name kept; `instance` is the one it is made for, which an error
/// names.
fn own_definition(
    project: &mut Project,
    instance: &InstanceId,
    shared: &DefinitionId,
) -> Result<DefinitionId, CommandError> {
    let taken: Vec<&str> = project
        .definitions
        .keys()
        .map(DefinitionId::as_str)
        .collect();
    let own = DefinitionId::new(next_free_id(&taken, "d"));
    let mut definition = project
        .definitions
        .get(shared)
        .ok_or_else(|| CommandError::UnknownDefinition {
            instance: instance.clone(),
            definition: shared.clone(),
        })?
        .clone();
    definition.id = own.clone();
    project.definitions.insert(own.clone(), definition);
    Ok(own)
}

/// Appends a copy of `source` (an instance of `next`) to `next`, placed
/// by `transform`, named as a duplicate is and with the next free id,
/// its other marks the source's; linked or with a definition of its own
/// as `link` says, and cut as its source is ([`carry`]). Its id.
pub(super) fn place_copy(
    next: &mut Project,
    source: &FeatureInstance,
    transform: Transform,
    link: CopyLink,
) -> Result<InstanceId, CommandError> {
    let taken_ids: Vec<&str> = next.instances.iter().map(|i| i.id.as_str()).collect();
    let taken_names: Vec<&str> = next.instances.iter().map(|i| i.name.as_str()).collect();
    let id = InstanceId::new(next_free_id(&taken_ids, "i"));
    let name = copy_name(&taken_names, &source.name);
    let definition = match link {
        CopyLink::Linked => source.definition.clone(),
        CopyLink::Own => own_definition(next, &id, &source.definition)?,
    };
    next.instances.push(FeatureInstance {
        id: id.clone(),
        name,
        transform,
        definition,
        ..source.clone()
    });
    carry(next, &source.id, &id);
    Ok(id)
}

/// What cuts `source` in `project`: the operations whose targets hold it
/// and the Inlays whose drawn boundary does, and its tabs.
pub(crate) fn cut_by(
    project: &Project,
    source: &InstanceId,
) -> (Vec<OperationId>, Vec<OperationId>, Vec<PlacedTab>) {
    let operations = project
        .operations
        .iter()
        .filter(|o| o.targets().contains(source))
        .map(|o| o.id().clone())
        .collect();
    let boundaries = project
        .operations
        .iter()
        .filter_map(|o| match o {
            Operation::Inlay(inlay) if inlay.boundary.contains(source) => Some(inlay.id.clone()),
            _ => None,
        })
        .collect();
    let tabs = project
        .tabs
        .iter()
        .filter(|t| t.instance == *source)
        .cloned()
        .collect();
    (operations, boundaries, tabs)
}

/// Copy `copy` of `source` cut as `source` is in `project`: in every
/// operation's targets and every Inlay's boundary that hold `source`,
/// after what they hold (`nestApply.ts`), and with a copy of each of
/// `source`'s tabs, at the same point of the outline they share.
fn carry(project: &mut Project, source: &InstanceId, copy: &InstanceId) {
    let (operations, boundaries, tabs) = cut_by(project, source);
    join(project, copy, &operations, &boundaries, &tabs);
    let model_tabs = model_tabs_of(project, source);
    join_model_tabs(project, copy, &model_tabs);
}

/// The tabs on the model that `source` places (two-sided functional
/// spec, capability 163): a copy of a model carries them (capability
/// 170).
pub(crate) fn model_tabs_of(project: &Project, source: &InstanceId) -> Vec<ModelTab> {
    project
        .model_tabs
        .iter()
        .filter(|t| t.instance == *source)
        .cloned()
        .collect()
}

/// `copy` given each of `tabs`, a model's tabs, under the next free tab
/// ids (two-sided design, "Linked models and copies"): each copy has
/// tabs of its own, at the same points of the outline, which follow it
/// as a Profile's tabs follow theirs, linked copy or not. A project with
/// one side has no model tabs (validation's `bottom_side_in_one_sided`),
/// so a copy there is given none: the tabs are left behind.
pub(crate) fn join_model_tabs(project: &mut Project, copy: &InstanceId, tabs: &[ModelTab]) {
    if !project.stock.sides.is_two() || !tabs.is_empty() {
        return;
    }
    for tab in tabs {
        let id = crate::viewport::tabs::next_tab_id(project);
        project.model_tabs.push(ModelTab {
            id,
            instance: copy.clone(),
            ..tab.clone()
        });
    }
}

/// `copy` added to the targets of each of `operations` and the boundary
/// of each of `boundaries` that `project` has, where it is not yet, and
/// given each of `tabs`, under the next free tab ids. Construction
/// geometry is cut by nothing (capability 100): it joins no operation.
pub(crate) fn join(
    project: &mut Project,
    copy: &InstanceId,
    operations: &[OperationId],
    boundaries: &[OperationId],
    tabs: &[PlacedTab],
) {
    let construction = project
        .instances
        .iter()
        .any(|i| i.id == *copy && i.construction);
    if !construction {
        for operation in &mut project.operations {
            let id = operation.id().clone();
            if operations.contains(&id)
                && let Some(targets) = super::operations::targets_mut(operation)
                && !targets.contains(copy)
            {
                targets.push(copy.clone());
            }
            if let Operation::Inlay(inlay) = operation
                && boundaries.contains(&id)
                && !inlay.boundary.contains(copy)
            {
                inlay.boundary.push(copy.clone());
            }
        }
    }
    for tab in tabs {
        let id = crate::viewport::tabs::next_tab_id(project);
        project.tabs.push(PlacedTab {
            id,
            instance: copy.clone(),
            ..tab.clone()
        });
    }
}

/// `CopyInstances`: for each of `placements`, a copy of each of `ids`,
/// placed by the placement after the instance's own transform, named as
/// a duplicate is, linked as `link` says and cut as its source is; with
/// `group`, they and their sources are filed in a new group of that
/// name. The copies of one placement are in the Design Tree's order,
/// whatever order the selection was made in (`sourcesInAuthoredOrder`):
/// the order shapes are listed in is the order they are cut in.
pub(super) fn copy(
    project: &Project,
    ids: &[InstanceId],
    placements: &[Transform],
    group: Option<&str>,
    link: CopyLink,
) -> Result<Project, CommandError> {
    if ids.is_empty() {
        return Err(CommandError::NothingSelected);
    }
    if placements.is_empty() {
        return Err(CommandError::NothingToDo);
    }
    require_all(project, ids)?;
    let sources: Vec<&FeatureInstance> = project
        .instances
        .iter()
        .filter(|instance| ids.contains(&instance.id))
        .collect();
    let mut next = project.clone();
    for placement in placements {
        for original in &sources {
            let transform = original.transform.then(*placement);
            // A project every reader would refuse is refused here.
            if let Some(definition) = project.definitions.get(&original.definition) {
                for profile in &definition.profiles {
                    transform.apply_polyline(profile)?;
                }
            }
            let source = FeatureInstance {
                locked: false,
                ..(*original).clone()
            };
            place_copy(&mut next, &source, transform, link)?;
        }
    }
    // An array's copies and their sources are one group.
    if let Some(name) = group {
        let made: Vec<InstanceId> = next
            .instances
            .iter()
            .skip(project.instances.len())
            .map(|instance| instance.id.clone())
            .collect();
        let mut filed = ids.to_vec();
        filed.extend(made);
        next = super::groups::new_group(&next, name, &filed, true)?;
    }
    Ok(next)
}

/// Whether `a` and `b` are one model but for the id: the same name,
/// file and settings, and the same geometry (a payload compares by
/// pointer first, so the very model copied is found at once).
fn same_model(a: &Model, b: &Model) -> bool {
    a.name == b.name && a.source == b.source && a.shape == b.shape
}

/// The model `held` in `next`, for the pasted instance `placed`: the
/// project's own when it holds that model, else `held` added under its
/// id, or under the next free `m<n>` when the id is another model's.
/// The instance keeps the model's Top against this project's stock.
fn paste_model(
    next: &mut Project,
    held: &ClipModel,
    placed: &mut FeatureInstance,
) -> Result<ModelId, CommandError> {
    // Where the stock top is, here and where it was copied: a model is
    // placed from the top down, and a stock with no thickness has none.
    let thickness_mm = next
        .stock
        .thickness_mm
        .ok_or(JobError::ModelNeedsThickness)?;
    let lift_mm = thickness_mm - held.thickness_mm.unwrap_or(thickness_mm);
    if lift_mm != 0.0 {
        placed.z_top_mm = placed.z_top_mm.map(|z| round_length_mm(z + lift_mm));
        placed.z_bottom_mm = placed.z_bottom_mm.map(|z| round_length_mm(z + lift_mm));
    }
    if let Some(own) = next.models.iter().find(|m| same_model(m, &held.model)) {
        return Ok(own.id.clone());
    }
    let taken: Vec<&str> = next.models.iter().map(|m| m.id.as_str()).collect();
    let id = if taken.contains(&held.model.id.as_str()) {
        ModelId::new(next_free_id(&taken, "m"))
    } else {
        held.model.id.clone()
    };
    next.models.push(Model {
        id: id.clone(),
        ..held.model.clone()
    });
    Ok(id)
}

/// `PasteShapes`: each clip a new instance at the clip's transform,
/// visible and unlocked, joined to the operations and boundaries the clip
/// names that the project has, with the clip's tabs. With `link`
/// [`CopyLink::Linked`] a clip whose definition the project has, with the
/// same outline, sizes and model, places that definition; else the clip's
/// is added under a new id. A clip of a model brings the model when the
/// project does not hold it (phase 7, [`paste_model`]), and keeps its Top
/// against this project's stock, and its tabs, in a two-sided project
/// (capability 170). A name the project already has becomes
/// a copy's (`square (2)`); a free one is kept. A clip's group is kept
/// when this project has it.
pub(super) fn paste(
    project: &Project,
    clips: &[Clip],
    link: CopyLink,
) -> Result<Project, CommandError> {
    if clips.is_empty() {
        return Err(CommandError::NothingToDo);
    }
    let mut next = project.clone();
    for clip in clips {
        if clip.definition.profiles.is_empty() {
            return Err(CommandError::EmptyOutline);
        }
        for profile in &clip.definition.profiles {
            clip.instance.transform.apply_polyline(profile)?;
        }
        let shared = clip.instance.definition.clone();
        let instances: Vec<&str> = next.instances.iter().map(|i| i.id.as_str()).collect();
        let instance = InstanceId::new(next_free_id(&instances, "i"));
        let names: Vec<&str> = next.instances.iter().map(|i| i.name.as_str()).collect();
        let name = if names.contains(&clip.instance.name.as_str()) {
            copy_name(&names, &clip.instance.name)
        } else {
            clip.instance.name.clone()
        };
        let group = clip
            .instance
            .group
            .clone()
            .filter(|group| next.groups.iter().any(|f| f.id == *group));
        let mut placed = FeatureInstance {
            id: instance.clone(),
            definition: shared.clone(),
            name,
            visible: true,
            locked: false,
            group,
            ..clip.instance.clone()
        };
        // A model's clip brings the model where the project lacks it.
        let model = match (&clip.definition.model, &clip.model) {
            (None, _) => None,
            (Some(_), Some(held)) => Some(paste_model(&mut next, held, &mut placed)?),
            // A definition that names a model the clip does not bring
            // would name none here.
            (Some(named), None) => {
                return Err(JobError::UnknownModel { id: named.clone() }.into());
            }
        };
        let linked = link == CopyLink::Linked
            && next.definitions.get(&shared).is_some_and(|definition| {
                definition.profiles == clip.definition.profiles
                    && definition.shape == clip.definition.shape
                    && definition.model == model
            });
        if !linked {
            let definitions: Vec<&str> =
                next.definitions.keys().map(DefinitionId::as_str).collect();
            let definition = DefinitionId::new(next_free_id(&definitions, "d"));
            let mut pasted = clip.definition.clone();
            pasted.id = definition.clone();
            pasted.name.clone_from(&placed.name);
            pasted.model = model;
            next.definitions.insert(definition.clone(), pasted);
            placed.definition = definition;
        }
        next.instances.push(placed);
        join(
            &mut next,
            &instance,
            &clip.operations,
            &clip.boundaries,
            &clip.tabs,
        );
        join_model_tabs(&mut next, &instance, &clip.model_tabs);
    }
    Ok(next)
}
