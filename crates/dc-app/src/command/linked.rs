// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What linked copies share (phase 6 functional spec, capability 127a;
//! design, "Copies"): a change to one linked copy's top and bottom, its
//! construction mark, the operations that cut it or its tabs is made to
//! every copy, in the same step.
//!
//! A linked copy is still only an instance that shares a feature
//! definition: nothing records that copies share these, so the project
//! format is unchanged. [`share`] runs after every command instead. For
//! each set of linked copies and each kind of shared state it finds the
//! copies whose state the command changed. When some but not all did,
//! the first of them in the project's order leads and every other copy
//! takes its state. When none did, copies that differed already (a
//! project made before) are left as they are; when all did, the command
//! changed each as it meant to (a new outline re-seats every copy's
//! tabs), and is not second-guessed.

use std::collections::BTreeMap;

use dc_project::{DefinitionId, FeatureInstance, InstanceId, Operation, PlacedTab, Project, TabId};

/// How near two tabs' points are, mm, to be one place on the outline.
const SAME_PLACE_MM: f64 = 1e-9;

/// Every instance that shares `id`'s definition in `project`, `id` among
/// them, in the project's order; `id` alone when it shares none, and
/// nothing when the project has no such instance.
pub(crate) fn copies_of(project: &Project, id: &InstanceId) -> Vec<InstanceId> {
    let Some(definition) = project
        .instances
        .iter()
        .find(|i| i.id == *id)
        .map(|i| &i.definition)
    else {
        return Vec::new();
    };
    project
        .instances
        .iter()
        .filter(|i| i.definition == *definition)
        .map(|i| i.id.clone())
        .collect()
}

/// Makes `after`, what a command made of `before`, share among linked
/// copies what changed on one of them: its top and bottom, its
/// construction mark (a copy marked leaves every operation, as one marked
/// by itself does), the operations that cut it, and its tabs.
pub(crate) fn share(before: &Project, after: &mut Project) {
    let mut sets: BTreeMap<DefinitionId, Vec<InstanceId>> = BTreeMap::new();
    for instance in &after.instances {
        sets.entry(instance.definition.clone())
            .or_default()
            .push(instance.id.clone());
    }
    let mut fresh = highest_tab_number(after);
    for (definition, members) in sets {
        if members.len() < 2 {
            continue;
        }
        // A copy the command made was not there to be changed.
        let existing: Vec<InstanceId> = members
            .iter()
            .filter(|m| before.instances.iter().any(|i| i.id == **m))
            .cloned()
            .collect();
        if let Some(leader) = leader(&existing, |m| depth(before, m) != depth(after, m)) {
            share_depth(after, &members, &leader);
        }
        if let Some(leader) = leader(&existing, |m| {
            construction(before, m) != construction(after, m)
        }) {
            share_construction(after, &members, &leader);
        }
        if let Some(leader) = leader(&existing, |m| {
            membership(before, after, m) != membership(after, after, m)
        }) {
            share_operations(after, &members, &leader);
        }
        // A new outline re-seats every copy's tabs itself.
        if before.definitions.get(&definition) == after.definitions.get(&definition)
            && let Some(leader) = leader(&existing, |m| tabs_on(before, m) != tabs_on(after, m))
        {
            share_tabs(before, after, &members, &leader, &mut fresh);
        }
    }
}

/// The first of `existing` that `changed`, when some but not all did.
fn leader(existing: &[InstanceId], changed: impl Fn(&InstanceId) -> bool) -> Option<InstanceId> {
    let changed: Vec<&InstanceId> = existing.iter().filter(|m| changed(m)).collect();
    if changed.len() == existing.len() {
        return None;
    }
    changed.first().map(|m| (*m).clone())
}

fn instance<'a>(project: &'a Project, id: &InstanceId) -> Option<&'a FeatureInstance> {
    project.instances.iter().find(|i| i.id == *id)
}

/// The top and bottom of `id`, as their bits: a change is any change of
/// the stored value, not a nearness.
fn depth(project: &Project, id: &InstanceId) -> Option<(Option<u64>, Option<u64>)> {
    instance(project, id).map(|i| {
        (
            i.z_top_mm.map(f64::to_bits),
            i.z_bottom_mm.map(f64::to_bits),
        )
    })
}

fn construction(project: &Project, id: &InstanceId) -> Option<bool> {
    instance(project, id).map(|i| i.construction)
}

/// Whether each operation of `listed` cuts `id` in `project`, and whether
/// it is in an Inlay's boundary there; an operation `project` lacks
/// holds it in neither.
fn membership(project: &Project, listed: &Project, id: &InstanceId) -> Vec<(bool, bool)> {
    listed
        .operations
        .iter()
        .map(|o| {
            project
                .operations
                .iter()
                .find(|p| p.id() == o.id())
                .map_or((false, false), |p| {
                    (p.targets().contains(id), in_boundary(p, id))
                })
        })
        .collect()
}

fn in_boundary(operation: &Operation, id: &InstanceId) -> bool {
    matches!(operation, Operation::Inlay(inlay) if inlay.boundary.contains(id))
}

/// The tabs on `id`, in the project's order.
fn tabs_on<'a>(project: &'a Project, id: &InstanceId) -> Vec<&'a PlacedTab> {
    project.tabs.iter().filter(|t| t.instance == *id).collect()
}

fn share_depth(project: &mut Project, members: &[InstanceId], leader: &InstanceId) {
    let Some((top, bottom)) = instance(project, leader).map(|i| (i.z_top_mm, i.z_bottom_mm)) else {
        return;
    };
    for copy in &mut project.instances {
        if members.contains(&copy.id) {
            copy.z_top_mm = top;
            copy.z_bottom_mm = bottom;
        }
    }
}

fn share_construction(project: &mut Project, members: &[InstanceId], leader: &InstanceId) {
    let Some(marked) = construction(project, leader) else {
        return;
    };
    for copy in &mut project.instances {
        if members.contains(&copy.id) {
            copy.construction = marked;
        }
    }
    // Construction geometry is never cut (capability 100).
    if marked {
        for operation in &mut project.operations {
            if let Some(targets) = super::operations::targets_mut(operation) {
                targets.retain(|t| !members.contains(t));
            }
            if let Operation::Inlay(inlay) = operation {
                inlay.boundary.retain(|b| !members.contains(b));
            }
        }
    }
}

/// Every member in the operations and boundaries `leader` is in, and in
/// no other; one that is construction geometry joins none.
fn share_operations(project: &mut Project, members: &[InstanceId], leader: &InstanceId) {
    let marked: Vec<InstanceId> = members
        .iter()
        .filter(|m| construction(project, m) == Some(true))
        .cloned()
        .collect();
    let others: Vec<&InstanceId> = members.iter().filter(|m| *m != leader).collect();
    for operation in &mut project.operations {
        let (cut, bounded) = (
            operation.targets().contains(leader),
            in_boundary(operation, leader),
        );
        if let Some(targets) = super::operations::targets_mut(operation) {
            align(targets, &others, cut, &marked);
        }
        if let Operation::Inlay(inlay) = operation {
            align(&mut inlay.boundary, &others, bounded, &marked);
        }
    }
}

/// `others` in `list` after what it holds when `held`, else out of it;
/// the `marked` are never put in.
fn align(list: &mut Vec<InstanceId>, others: &[&InstanceId], held: bool, marked: &[InstanceId]) {
    if held {
        for other in others {
            if !list.contains(other) && !marked.contains(other) {
                list.push((*other).clone());
            }
        }
    } else {
        list.retain(|t| !others.contains(&t));
    }
}

/// The largest `n` of the `tab<n>` ids `project` uses, 0 for none.
fn highest_tab_number(project: &Project) -> u64 {
    project
        .tabs
        .iter()
        .filter_map(|t| t.id.as_str().strip_prefix("tab")?.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
}

/// Whether `a` and `b` are at one place of the outline.
fn same_place(a: &PlacedTab, b: &PlacedTab) -> bool {
    a.profile == b.profile
        && (a.x_mm - b.x_mm).abs() <= SAME_PLACE_MM
        && (a.y_mm - b.y_mm).abs() <= SAME_PLACE_MM
}

/// Every other member's tabs made `leader`'s, at the same points of the
/// outline they share. A member's tab at the place a leader's tab was
/// before the change keeps its id; the others take fresh ones, past
/// `fresh`.
fn share_tabs(
    before: &Project,
    project: &mut Project,
    members: &[InstanceId],
    leader: &InstanceId,
    fresh: &mut u64,
) {
    let led: Vec<PlacedTab> = tabs_on(project, leader).into_iter().cloned().collect();
    let was: Vec<PlacedTab> = tabs_on(before, leader).into_iter().cloned().collect();
    for member in members.iter().filter(|m| *m != leader) {
        let mut own: Vec<PlacedTab> = tabs_on(project, member).into_iter().cloned().collect();
        let mut made = Vec::with_capacity(led.len());
        for tab in &led {
            // The member's tab where this one was, or is when it is new.
            let place = was.iter().find(|w| w.id == tab.id).unwrap_or(tab);
            let id = match own.iter().position(|o| same_place(o, place)) {
                Some(at) => own.remove(at).id,
                None => {
                    *fresh = fresh.saturating_add(1);
                    TabId::new(format!("tab{fresh}"))
                }
            };
            made.push(PlacedTab {
                id,
                instance: member.clone(),
                ..tab.clone()
            });
        }
        project.tabs.retain(|t| t.instance != *member);
        project.tabs.extend(made);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_geometry::Transform;
    use dc_project::InstanceId;
    use dc_project::test_support::sample_project;

    /// The sample's rectangle and a linked copy of it.
    fn two_linked() -> Project {
        let mut project = sample_project();
        let mut copy = project.instances[0].clone();
        copy.id = InstanceId::new("i2");
        copy.transform = Transform::translate(70.0, 10.0);
        project.instances.push(copy);
        project
    }

    /// Capability 127a: a top and a bottom set on one linked copy are set
    /// on every copy; set on every copy alike, each keeps its own.
    #[test]
    fn a_depth_set_on_one_linked_copy_is_set_on_every_copy() {
        let before = two_linked();
        let mut after = before.clone();
        after.instances[1].z_top_mm = Some(4.0);
        after.instances[1].z_bottom_mm = Some(1.0);
        share(&before, &mut after);
        for instance in &after.instances {
            assert_eq!(
                (instance.z_top_mm, instance.z_bottom_mm),
                (Some(4.0), Some(1.0)),
                "{}",
                instance.id
            );
        }
    }

    /// Capability 127a: copies whose depths already differ are left so
    /// by a change of anything else.
    #[test]
    fn differing_depths_stay_until_one_is_changed() {
        let mut before = two_linked();
        before.instances[1].z_top_mm = Some(5.0);
        let mut after = before.clone();
        after.instances[0].name = "renamed".to_owned();
        share(&before, &mut after);
        assert_eq!(after.instances[0].z_top_mm, Some(6.0));
        assert_eq!(after.instances[1].z_top_mm, Some(5.0));
    }
}
