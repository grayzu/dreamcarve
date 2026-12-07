// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `AddAlignmentHoles` (two-sided functional spec, capability 159;
//! `docs/specs/phase-7/two-sided-design.md`, "Alignment holes", step 4):
//! the circles where `dc_job::sides::alignment_holes` puts them, in a
//! group of their own, and one ordinary Drill on the top side through
//! them, as one undo step. They are ordinary shapes and an ordinary
//! operation: the user may move them, add more or delete them.

use dc_geometry::Transform;
use dc_project::{Face, Operation, Project, Shape};

use super::groups;
use super::shapes::{self, NewShape};
use crate::error::CommandError;

/// `project` with alignment holes of `diameter_mm`: the circles in a new
/// group `group`, named `hole` and a number, and `drill` naming them, on
/// the top side, its depth the stock's thickness (a through cut, so it
/// goes its own through-cut allowance below the stock bottom and no
/// more: S2). It goes after the top side's last operation, so the list
/// reads in the order the job is cut.
///
/// # Errors
///
/// What [`dc_job::sides::alignment_holes`] refuses (one side, no
/// thickness, a diameter that is no length, no room), and
/// [`CommandError::NothingToDo`] for a `drill` that is not a Drill.
pub(super) fn add(
    project: &Project,
    diameter_mm: f64,
    group: &str,
    hole: &str,
    drill: &Operation,
) -> Result<Project, CommandError> {
    if diameter_mm > 0.0 {
        return Err(CommandError::NothingToDo);
    }
    let holes = dc_job::sides::alignment_holes(project, diameter_mm)?;
    let thickness_mm = project
        .stock
        .thickness_mm
        .ok_or(dc_job::JobError::ModelNeedsThickness)?;
    let Operation::Drill(drill) = drill else {
        return Err(CommandError::NothingToDo);
    };
    if project.operations.iter().any(|op| op.id() == &drill.id) {
        return Err(CommandError::DuplicateId {
            kind: "an operation",
            id: drill.id.as_str().to_owned(),
        });
    }
    let circle = Shape::Circle { diameter_mm };
    let profiles = circle
        .outline(project.flatten_tolerance_mm)
        .and_then(Result::ok)
        .ok_or(CommandError::NothingToDo)?;
    let mut next = groups::new_group(project, group, &[], false)?;
    let filed = next.groups.last().map(|g| g.id.clone());
    let mut names = Vec::new();
    for _ in holes.centres() {
        // The least numbers no shape has, as a drawn shape's name is.
        let name = (1u32..)
            .map(|n| format!("{hole} {n}"))
            .find(|name| !names.contains(name) && !next.instances.iter().any(|i| &i.name == name))
            .unwrap_or_else(|| hole.to_owned());
        names.push(name);
    }
    let new: Vec<NewShape> = holes
        .centres()
        .into_iter()
        .zip(names)
        .map(|(centre, name)| NewShape {
            name,
            shape: Some(circle.clone()),
            profiles: profiles.clone(),
            transform: Transform::translate(centre.x, centre.y),
            construction: false,
            group: filed.clone(),
        })
        .collect();
    let before = next.instances.len();
    next = shapes::add(&next, &new)?;
    let mut drill = drill.clone();
    drill.targets = next
        .instances
        .iter()
        .skip(before)
        .map(|instance| instance.id.clone())
        .collect();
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
