// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `AddModelTab` and `UpdateModelTabs` (two-sided functional spec,
//! capability 163; `docs/specs/phase-7/two-sided-design.md`, "Visual
//! design", the Tab tool on a model; slice 34): what a model's tab must
//! be for the command to store it. Its sizes are checked as numbers
//! only: a width or a thickness that is no size, or a thickness above
//! the stock's, is stored and shown at its field as validation's
//! `model_tab_size`, as any other value typed into the window.

use dc_project::{ModelTab, Project};

use super::{finite, instances};
use crate::error::{CommandError, ModelTabRefusal};

/// Whether `tab` can be stored in `project`: its numbers finite, the
/// project cut from two sides, and the tab on the outer edge of an
/// instance of a model.
///
/// # Errors
///
/// [`CommandError::InvalidValue`] for a number that is not finite;
/// [`CommandError::UnknownInstance`] and [`CommandError::UnknownDefinition`]
/// for what the project has not; [`CommandError::ModelTab`] for a
/// one-sided project, a drawn shape, an outline the model has not, or the
/// edge of a hole.
pub(super) fn check(project: &Project, tab: &ModelTab) -> Result<(), CommandError> {
    finite("model_tabs[].x_mm", tab.x_mm)?;
    finite("model_tabs[].y_mm", tab.y_mm)?;
    finite("model_tabs[].width_mm", tab.width_mm)?;
    finite("model_tabs[].thickness_mm", tab.thickness_mm)?;
    if !project.stock.sides.is_two() {
        return Err(CommandError::ModelTab(ModelTabRefusal::OneSided));
    }
    let instance = instances::find(project, &tab.instance)?;
    let definition = project
        .definitions
        .get(&instance.definition)
        .ok_or_else(|| CommandError::UnknownDefinition {
            instance: instance.id.clone(),
            definition: instance.definition.clone(),
        })?;
    let name = instance.name.clone();
    if definition.model.is_none() {
        return Err(CommandError::ModelTab(ModelTabRefusal::NotAModel { name }));
    }
    if definition.profiles.get(tab.profile).is_none() {
        return Err(CommandError::ModelTab(ModelTabRefusal::NoOutline {
            name,
            profile: tab.profile,
        }));
    }
    if definition.is_hole(tab.profile) {
        return Err(CommandError::ModelTab(ModelTabRefusal::OnHole { name }));
    }
    Ok(())
}
