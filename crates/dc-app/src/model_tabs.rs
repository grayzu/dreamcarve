// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's **Tabs** in its Properties (two-sided functional spec,
//! capability 163; the maintainer's report of 2026-12-09, "How do I add
//! tabs to my two sided 3d model?"): in a project cut from two sides,
//! the one selected instance of a mesh shows how many tabs it has,
//! **Place tabs**, which selects it and arms the Tab tool
//! ([`App::place_model_tabs`]), **Add evenly** with a **Count**, which
//! replaces its tabs with that many spaced equally round its outer
//! outline ([`dc_job::sides::model_tabs_evenly`]), and **Clear tabs**.
//! Each change is one [`Command::SetModelTabs`], one undo step.
//!
//! A one-sided project has no model tabs (a Profile's tabs hold a part
//! cut from one side), and a heightmap has no edge line to stand one
//! on: neither shows the group.
//!
//! *Add evenly* puts its tabs at the default width and thickness
//! ([`MODEL_TAB_WIDTH_MM`], [`MODEL_TAB_THICKNESS_MM`]), as the Tab tool
//! places a model's tab (slice 34), and moves none off a corner: a
//! model's outline is its silhouette, and a model tab is no bit's path,
//! which a Profile's `avoid_corners` is measured along. A count the
//! outline is too short for is said at the Count field
//! ([`evenly`]'s refusal, `ModelTabRefusal::TooShort`), before the
//! button is pressed.

use dc_project::{
    InstanceId, MODEL_TAB_THICKNESS_MM, MODEL_TAB_WIDTH_MM, ModelShape, Project, TabId,
};

use crate::app::App;
use crate::command::Command;
use crate::error::{CommandError, ModelTabRefusal};
use crate::strings::StrKey;

/// The count *Add evenly* offers before one is typed: four tabs, a
/// quarter of the way apart, as the book advises.
pub const EVENLY_COUNT: u32 = 4;

/// A model's Tabs group, in its Properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabsGroup {
    /// The instance of the model.
    pub instance: InstanceId,
    /// The group's heading: *Tabs*.
    pub heading: String,
    /// The heading's help.
    pub help: String,
    /// How many tabs it has, in words: *4 tabs*, *No tabs yet*.
    pub count: String,
    /// Its tabs, in file order.
    pub tabs: Vec<TabId>,
    /// *Place tabs* and its help.
    pub place: (String, String),
    /// The Count field's label and help.
    pub count_field: (String, String),
    /// *Add evenly* and its help.
    pub evenly: (String, String),
    /// *Clear tabs* and its help.
    pub clear: (String, String),
}

/// Whether instance `id` of `project` can carry model tabs: a mesh
/// model's, or a drawn shape's (twins-and-through capability 235), in a
/// project cut from two sides.
fn carries_tabs(project: &Project, id: &InstanceId) -> bool {
    if project.stock.sides.is_two() && project.is_drawn_shape(id) {
        return true;
    }
    project.stock.sides.is_two()
        && project
            .instances
            .iter()
            .find(|i| i.id == *id)
            .and_then(|i| project.definitions.get(&i.definition))
            .and_then(|d| d.model.as_ref())
            .and_then(|m| project.models.iter().find(|model| model.id == *m))
            .is_some_and(|model| matches!(model.shape, ModelShape::Mesh(_)))
}

/// The Tabs group of instance `id`: `None` in a one-sided project, and
/// for an instance that places neither a mesh nor a drawn shape.
#[must_use]
pub fn group(app: &App, id: &InstanceId) -> Option<TabsGroup> {
    let project = app.project();
    if !carries_tabs(project, id) {
        return None;
    }
    let strings = app.strings();
    let tabs: Vec<TabId> = project
        .model_tabs
        .iter()
        .filter(|t| t.instance == *id)
        .map(|t| t.id.clone())
        .collect();
    let count = if tabs.is_empty() {
        strings.get(StrKey::ModelTabsNone).to_owned()
    } else {
        strings.fmt(
            StrKey::ModelTabsCount,
            &[("count", &tabs.len().to_string())],
        )
    };
    let pair =
        |label: StrKey, help: StrKey| (strings.get(label).to_owned(), strings.get(help).to_owned());
    Some(TabsGroup {
        instance: id.clone(),
        heading: strings.get(StrKey::ModelTabs).to_owned(),
        help: strings.get(StrKey::ModelTabsHelp).to_owned(),
        count,
        tabs,
        place: pair(StrKey::ModelTabsPlace, StrKey::ModelTabsPlaceHelp),
        count_field: pair(
            StrKey::ModelTabsEvenlyCount,
            StrKey::ModelTabsEvenlyCountHelp,
        ),
        evenly: pair(StrKey::ModelTabsEvenly, StrKey::ModelTabsEvenlyHelp),
        clear: pair(StrKey::ModelTabsClear, StrKey::ModelTabsClearHelp),
    })
}

/// *Add evenly* with `count` typed: instance `id`'s tabs replaced by
/// `count` spaced equally round each of its outer outlines, at the
/// default width and thickness, one [`Command::SetModelTabs`].
///
/// # Errors
///
/// [`CommandError::ModelTab`] with [`ModelTabRefusal::Count`] for a
/// count that is not a whole number, 1 or more; then what
/// [`dc_job::sides::model_tabs_evenly`] refuses (one side, a drawn
/// shape, a heightmap, an outline too short for the tabs); and
/// [`CommandError::NothingToDo`] when the tabs are there already.
pub fn evenly(project: &Project, id: &InstanceId, count: &str) -> Result<Command, CommandError> {
    let count = count
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or(CommandError::ModelTab(ModelTabRefusal::Count))?;
    // A drawn shape's tabs take a Profile tab's width and a thickness for
    // the stock (twins-and-through capability 233).
    let (width_mm, thickness_mm) = if project.is_drawn_shape(id) {
        (
            dc_project::SHAPE_TAB_WIDTH_MM,
            dc_project::shape_tab_thickness_mm(&project.stock),
        )
    } else {
        (MODEL_TAB_WIDTH_MM, MODEL_TAB_THICKNESS_MM)
    };
    let tabs = dc_job::sides::model_tabs_evenly(project, id, count, width_mm, thickness_mm)?;
    // The same tabs, but for their ids, are nothing to do.
    let mine: Vec<_> = project
        .model_tabs
        .iter()
        .filter(|t| t.instance == *id)
        .collect();
    let same = mine.len() == tabs.len()
        && mine.iter().zip(&tabs).all(|(was, new)| {
            (
                was.profile,
                was.x_mm,
                was.y_mm,
                was.width_mm,
                was.thickness_mm,
            ) == (
                new.profile,
                new.x_mm,
                new.y_mm,
                new.width_mm,
                new.thickness_mm,
            )
        });
    if same {
        return Err(CommandError::NothingToDo);
    }
    Ok(Command::SetModelTabs {
        instance: id.clone(),
        tabs,
    })
}

/// *Clear tabs*: every tab of instance `id` deleted, one
/// [`Command::SetModelTabs`].
///
/// # Errors
///
/// [`CommandError::NothingToDo`] when it has none.
pub fn clear(project: &Project, id: &InstanceId) -> Result<Command, CommandError> {
    if !project.model_tabs.iter().any(|t| t.instance == *id) {
        return Err(CommandError::NothingToDo);
    }
    Ok(Command::SetModelTabs {
        instance: id.clone(),
        tabs: Vec::new(),
    })
}
