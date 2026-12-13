// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Twins: an operation and its counterpart on the other side of a
//! two-sided project, kept equal but for each one's own settings
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 188–194 and
//! 199, S33; design addendum, "dc-job"). Each function is the one the
//! window's commands (`dc_app::Command::CopyToOtherSide`, `LinkTwins`,
//! `Unlink`, `DeleteBoth`, `AddTwins`) and the command line (`dreamcarve
//! sides copy`, `sides link`, `sides unlink`) both call, so the two
//! cannot differ: each takes a project and returns it changed, or why
//! not ([`TwinError`], in the window's words). What is shared is
//! `dc_project::twin`'s rule; a twin copies settings, never toolpaths, a
//! side or a program (S33).

use dc_project::twin::{TwinRefusal, carried, differences, may_have_twin, shared_settings};
use dc_project::{Depth, Face, Operation, OperationId, Project};

use crate::sides::next_free_id;

/// Why a twin could not be made, linked, unlinked or deleted. Each says
/// it in the window's words.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TwinError {
    /// The project has no operation with this id.
    #[error("the project has no operation `{id}`")]
    UnknownOperation {
        /// The id that was named.
        id: OperationId,
    },
    /// Twins are for a project cut from two sides.
    #[error("the project has one side: set Sides to Two on the Stock step first")]
    OneSided,
    /// The kind cannot have a twin, or a `rest_of` cannot be named
    /// across.
    #[error("{0}")]
    Refused(TwinRefusal),
    /// The operation has a twin already: one twin each.
    #[error("`{name}` is linked to `{twin}` on the {side} side: unlink it first")]
    Linked {
        /// The operation.
        name: String,
        /// Its twin's name.
        twin: String,
        /// Its twin's side.
        side: &'static str,
    },
    /// The two are on one side.
    #[error("`{a}` and `{b}` are both on the {side} side: twins are on opposite sides")]
    SameSide {
        /// One.
        a: String,
        /// The other.
        b: String,
        /// The side.
        side: &'static str,
    },
    /// The operation has no twin.
    #[error("`{name}` has no twin")]
    NotTwinned {
        /// The operation.
        name: String,
    },
    /// An operation named as its own twin.
    #[error("an operation cannot be its own twin")]
    Itself,
}

impl From<TwinRefusal> for TwinError {
    fn from(refusal: TwinRefusal) -> Self {
        Self::Refused(refusal)
    }
}

/// `id`'s operation in `project`.
fn find<'p>(project: &'p Project, id: &OperationId) -> Result<&'p Operation, TwinError> {
    project
        .operations
        .iter()
        .find(|o| o.id() == id)
        .ok_or_else(|| TwinError::UnknownOperation { id: id.clone() })
}

/// The refusal for `op`, which has a twin.
fn linked(project: &Project, op: &Operation) -> TwinError {
    let twin = op
        .twin()
        .and_then(|id| project.operations.iter().find(|o| o.id() == id));
    TwinError::Linked {
        name: op.name().to_owned(),
        twin: twin.map_or_else(
            || op.twin().map(|t| t.as_str().to_owned()).unwrap_or_default(),
            |t| t.name().to_owned(),
        ),
        side: twin.map_or(op.face().other(), Operation::face).as_str(),
    }
}

/// `Ok` when `op` may get a twin now: a two-sided project, a kind that
/// may have one, and none yet.
fn may_get_twin(project: &Project, op: &Operation) -> Result<(), TwinError> {
    if !project.stock.sides.is_two() {
        return Err(TwinError::OneSided);
    }
    may_have_twin(op)?;
    if op.twin().is_some() {
        return Err(linked(project, op));
    }
    Ok(())
}

/// Whether *Copy to the other side* of `op` makes both To the middle: a
/// Through Profile or Pocket, which from the top would free the part
/// before the turn (capability 195).
#[must_use]
pub fn copies_to_the_middle(op: &Operation) -> bool {
    match op {
        Operation::Profile(o) => o.depth == Some(Depth::Through),
        Operation::Pocket(o) => o.depth == Some(Depth::Through),
        _ => false,
    }
}

/// `op` with its depth To the middle, for [`copies_to_the_middle`].
fn to_the_middle(op: Operation) -> Operation {
    match op {
        Operation::Profile(mut o) => {
            o.depth = Some(Depth::Middle);
            Operation::Profile(o)
        }
        Operation::Pocket(mut o) => {
            o.depth = Some(Depth::Middle);
            Operation::Pocket(o)
        }
        other => other,
    }
}

/// *Copy to the other side* (capability 190): `id`'s twin, or with
/// `linked` false an unlinked copy (`sides copy --unlinked`), on the
/// other side, at the end of that side's list, with the same name and a
/// fresh id; a Through Profile or Pocket and its twin both To the middle.
/// Returns the project and the new operation's id.
///
/// # Errors
///
/// [`TwinError`]: an unknown id, one side, a refused kind, a twin
/// already (when `linked`), a `rest_of` with no twin.
pub fn copy_to_other_side(
    project: &Project,
    id: &OperationId,
    linked: bool,
) -> Result<(Project, OperationId), TwinError> {
    let op = find(project, id)?;
    if linked {
        may_get_twin(project, op)?;
    } else {
        if !project.stock.sides.is_two() {
            return Err(TwinError::OneSided);
        }
        may_have_twin(op)?;
    }
    let taken: Vec<&str> = project.operations.iter().map(|o| o.id().as_str()).collect();
    let new_id = OperationId::new(next_free_id(&taken, "op"));
    let face = op.face().other();
    // The copy's own settings: its id, its side, no twin yet; the rest
    // carried as a twin carries them, Left and Right swapped.
    let own = op
        .clone()
        .with_id(new_id.clone())
        .with_face(face)
        .with_twin(None)
        .with_stop_after(None);
    let mut copy = carried(project, op, &own)?;
    let mut original = op.clone();
    if linked {
        copy = copy.with_twin(Some(op.id().clone()));
        original = original.with_twin(Some(new_id.clone()));
        if copies_to_the_middle(op) {
            copy = to_the_middle(copy);
            original = to_the_middle(original);
        }
    }
    let mut next = project.clone();
    if let Some(slot) = next.operations.iter_mut().find(|o| o.id() == id) {
        *slot = original;
    }
    let at = next
        .operations
        .iter()
        .rposition(|o| o.face() == face)
        .map_or(next.operations.len(), |k| k + 1);
    next.operations.insert(at, copy);
    Ok((next, new_id))
}

/// The shared settings linking `to` to `from` changes on `to`, in
/// declaration order: the second line of *Link to…*'s item.
///
/// # Errors
///
/// As [`link`].
pub fn changes_on_link(
    project: &Project,
    from: &OperationId,
    to: &OperationId,
) -> Result<Vec<String>, TwinError> {
    let (a, b) = linkable(project, from, to)?;
    Ok(differences(project, a, b))
}

/// The two operations of a [`link`], checked.
fn linkable<'p>(
    project: &'p Project,
    from: &OperationId,
    to: &OperationId,
) -> Result<(&'p Operation, &'p Operation), TwinError> {
    if from == to {
        return Err(TwinError::Itself);
    }
    let (a, b) = (find(project, from)?, find(project, to)?);
    may_get_twin(project, a)?;
    may_get_twin(project, b)?;
    if a.face() == b.face() {
        return Err(TwinError::SameSide {
            a: a.name().to_owned(),
            b: b.name().to_owned(),
            side: a.face().as_str(),
        });
    }
    // One kind, and a `rest_of` that can be named across.
    carried(project, a, b)?;
    Ok((a, b))
}

/// *Link to…* (capability 192): `to` takes `from`'s shared settings and
/// keeps its own, and the two name each other.
///
/// # Errors
///
/// [`TwinError`]: an unknown id, one side, the same operation, one side
/// for both, another kind, either already linked, a refused kind, a
/// `rest_of` with no twin.
pub fn link(project: &Project, from: &OperationId, to: &OperationId) -> Result<Project, TwinError> {
    let (a, b) = linkable(project, from, to)?;
    let taken = carried(project, a, b)?.with_twin(Some(from.clone()));
    let giver = a.clone().with_twin(Some(to.clone()));
    let mut next = project.clone();
    for slot in &mut next.operations {
        if slot.id() == from {
            *slot = giver.clone();
        } else if slot.id() == to {
            *slot = taken.clone();
        }
    }
    Ok(next)
}

/// *Unlink* (capability 192): both keep their settings; neither names
/// the other. Also ends a broken link (`twin_broken`): every operation
/// naming `id`, and `id`'s own `twin`, are cleared.
///
/// # Errors
///
/// [`TwinError::UnknownOperation`], and [`TwinError::NotTwinned`] for an
/// operation no link names.
pub fn unlink(project: &Project, id: &OperationId) -> Result<Project, TwinError> {
    let op = find(project, id)?;
    let named = project.operations.iter().any(|o| o.twin() == Some(id));
    if op.twin().is_none() && !named {
        return Err(TwinError::NotTwinned {
            name: op.name().to_owned(),
        });
    }
    let partner = op.twin().cloned();
    let mut next = project.clone();
    for slot in &mut next.operations {
        if slot.id() == id
            || slot.twin() == Some(id)
            || partner
                .as_ref()
                .is_some_and(|p| slot.id() == p && slot.twin() == Some(id))
        {
            *slot = slot.clone().with_twin(None);
        }
    }
    Ok(next)
}

/// **Take the top's** and **Take the bottom's**, the fixes of
/// `twin_differs` (capability 194): the twin of `from` takes `from`'s
/// shared settings and keeps its own; the link stays.
///
/// # Errors
///
/// [`TwinError::UnknownOperation`], [`TwinError::NotTwinned`], and what
/// [`carried`] refuses (another kind, a `rest_of` with no twin).
pub fn take(project: &Project, from: &OperationId) -> Result<Project, TwinError> {
    let op = find(project, from)?;
    let Some(twin) = op.twin() else {
        return Err(TwinError::NotTwinned {
            name: op.name().to_owned(),
        });
    };
    let other = find(project, twin)?;
    let taken = carried(project, op, other)?;
    let mut next = project.clone();
    if let Some(slot) = next.operations.iter_mut().find(|o| o.id() == twin) {
        *slot = taken;
    }
    Ok(next)
}

/// Removes operation `id`; the other of its pair stays, unlinked
/// (capability 192).
///
/// # Errors
///
/// [`TwinError::UnknownOperation`].
pub fn delete(project: &Project, id: &OperationId) -> Result<Project, TwinError> {
    find(project, id)?;
    let mut next = project.clone();
    next.operations.retain(|o| o.id() != id);
    for slot in &mut next.operations {
        if slot.twin() == Some(id) {
            *slot = slot.clone().with_twin(None);
        }
    }
    Ok(next)
}

/// *Delete both* (capability 192): `id` and its twin.
///
/// # Errors
///
/// [`TwinError::UnknownOperation`], [`TwinError::NotTwinned`].
pub fn delete_both(project: &Project, id: &OperationId) -> Result<Project, TwinError> {
    let op = find(project, id)?;
    let Some(twin) = op.twin().cloned() else {
        return Err(TwinError::NotTwinned {
            name: op.name().to_owned(),
        });
    };
    let next = delete(project, id)?;
    if next.operations.iter().any(|o| o.id() == &twin) {
        delete(&next, &twin)
    } else {
        Ok(next)
    }
}

/// *Add twins* (capability 190's note): a twin on the bottom side for
/// each enabled or disabled top-side Surface Rough and Surface Finish
/// with none, in list order. The ids of the twins made.
///
/// # Errors
///
/// [`TwinError::OneSided`]; what [`copy_to_other_side`] refuses.
pub fn add_twins(project: &Project) -> Result<(Project, Vec<OperationId>), TwinError> {
    if !project.stock.sides.is_two() {
        return Err(TwinError::OneSided);
    }
    let mut next = project.clone();
    let mut made = Vec::new();
    for id in untwinned_surfaces(project) {
        let (after, new_id) = copy_to_other_side(&next, &id, true)?;
        next = after;
        made.push(new_id);
    }
    Ok((next, made))
}

/// The top side's surface operations with no twin, in list order: what
/// *Add twins* would twin.
#[must_use]
pub fn untwinned_surfaces(project: &Project) -> Vec<OperationId> {
    project
        .operations
        .iter()
        .filter(|o| {
            o.face() == Face::Top
                && o.twin().is_none()
                && matches!(o, Operation::SurfaceRough(_) | Operation::SurfaceFinish(_))
        })
        .map(|o| o.id().clone())
        .collect()
}

/// What a command made of `before` becomes when twins follow each other
/// (capability 192, S33): for each pair in `after` that was a pair in
/// `before`, when one's shared settings changed and the other's did not,
/// the other takes them. A pair whose both changed, or that cannot be
/// carried, is left as it is: validation says `twin_differs`, and the
/// user chooses.
pub fn follow(before: &Project, after: &mut Project) {
    let pairs: Vec<(OperationId, OperationId)> = after
        .operations
        .iter()
        .filter_map(|o| Some((o.id().clone(), o.twin()?.clone())))
        .filter(|(a, b)| a < b)
        .collect();
    for (a, b) in pairs {
        let was = |id: &OperationId| before.operations.iter().find(|o| o.id() == id);
        let now =
            |p: &Project, id: &OperationId| p.operations.iter().find(|o| o.id() == id).cloned();
        let (Some(was_a), Some(was_b)) = (was(&a), was(&b)) else {
            continue;
        };
        // Both named each other before, and still do.
        if was_a.twin() != Some(&b) || was_b.twin() != Some(&a) {
            continue;
        }
        let (Some(now_a), Some(now_b)) = (now(after, &a), now(after, &b)) else {
            continue;
        };
        if now_b.twin() != Some(&a) {
            continue;
        }
        let changed_a = shared_settings(was_a) != shared_settings(&now_a);
        let changed_b = shared_settings(was_b) != shared_settings(&now_b);
        let (from, onto) = match (changed_a, changed_b) {
            (true, false) => (now_a, now_b),
            (false, true) => (now_b, now_a),
            _ => continue,
        };
        if let Ok(taken) = carried(after, &from, &onto)
            && let Some(slot) = after.operations.iter_mut().find(|o| o.id() == onto.id())
        {
            *slot = taken;
        }
    }
}
