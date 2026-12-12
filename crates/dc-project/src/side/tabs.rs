// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tabs on drawn shapes as the number of sides has them
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 233 and 236;
//! the maintainer's decision of 2026-12-13): with one side a drawn
//! shape's tab is a Profile's ([`PlacedTab`]), a height above the bed;
//! with two it is the shape's ([`ModelTab`]), a thickness about the
//! middle of the stock, which every Profile of either side leaves. Each
//! way the tab keeps its id, place, width and shape, and the one number
//! carries over: a Height becomes a Thickness, and back. So two → one →
//! two gives the same tabs.
//!
//! A tab on a model is not changed either way: with two sides a model's
//! tab is its own, and a Profile tab round a model stays a Profile's.

use crate::ids::InstanceId;
use crate::model::{ModelTab, PlacedTab, Project};
use crate::side::Face;

impl Project {
    /// Whether `instance` places a drawn shape: an instance of this
    /// project whose definition is no model's. `false` when the instance
    /// or its definition is not in the project.
    #[must_use]
    pub fn is_drawn_shape(&self, instance: &InstanceId) -> bool {
        self.instances
            .iter()
            .find(|i| i.id == *instance)
            .and_then(|i| self.definitions.get(&i.definition))
            .is_some_and(|d| d.model.is_none())
    }

    /// The project with each Profile tab on a drawn shape made the
    /// shape's two-sided tab ([`ModelTab::from_placed`]), its height its
    /// thickness, after the model tabs it has; and how many it made.
    /// What a two-sided file of format 33 or 34 written before capability
    /// 233 holds is read so, and so is a project turned to two sides.
    #[must_use]
    pub fn tabs_made_two_sided(&self) -> (Project, usize) {
        let mut next = self.clone();
        let (drawn, kept): (Vec<PlacedTab>, Vec<PlacedTab>) = next
            .tabs
            .drain(..)
            .partition(|tab| self.is_drawn_shape(&tab.instance));
        next.tabs = kept;
        let count = drawn.len();
        next.model_tabs.extend(
            drawn
                .iter()
                .map(|tab| ModelTab::from_placed(tab, tab.height_mm)),
        );
        (next, count)
    }

    /// The project with each two-sided tab on a drawn shape made a
    /// Profile tab of the top side whose height is its thickness, after
    /// the Profile tabs it has; and how many it made. A project turned
    /// back to one side is so. A tab on a hole's edge holds its slug.
    #[must_use]
    pub fn tabs_made_one_sided(&self) -> (Project, usize) {
        let mut next = self.clone();
        let (drawn, kept): (Vec<ModelTab>, Vec<ModelTab>) = next
            .model_tabs
            .drain(..)
            .partition(|tab| self.is_drawn_shape(&tab.instance));
        next.model_tabs = kept;
        let count = drawn.len();
        next.tabs.extend(drawn.iter().map(|tab| {
            let on_hole = self
                .instances
                .iter()
                .find(|i| i.id == tab.instance)
                .and_then(|i| self.definitions.get(&i.definition))
                .is_some_and(|d| d.is_hole(tab.profile));
            PlacedTab {
                id: tab.id.clone(),
                instance: tab.instance.clone(),
                profile: tab.profile,
                x_mm: tab.x_mm,
                y_mm: tab.y_mm,
                width_mm: tab.width_mm,
                height_mm: tab.thickness_mm,
                shape: tab.shape,
                holds_slug: Some(on_hole),
                face: Face::Top,
            }
        }));
        (next, count)
    }
}
