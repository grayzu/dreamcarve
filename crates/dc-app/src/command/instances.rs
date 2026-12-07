// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The instance commands (functional spec, capabilities 58, 59 and 61):
//! transforms about the selection's bounding-box centre, linked copies,
//! deletion with its consequences, centring on the stock and fitting the
//! stock round the shapes. Bounds are the instances' outlines placed in
//! project space the way the preview places them: each definition profile
//! through the instance's transform.

use dc_geometry::{Point, Rect, Transform, approx_eq};
use dc_project::{DefinitionId, FeatureInstance, InstanceId, Project};

use crate::error::CommandError;
use crate::strings::{StrKey, Strings};

/// How far a transform coefficient may be from 1 or 0 and still count as
/// it, when naming a transform for its label.
const COEFFICIENT_TOLERANCE: f64 = 1e-9;

/// How far a linked copy sits from its original, mm, in X and in Y
/// (capability 59).
const DUPLICATE_OFFSET_MM: f64 = 10.0;

/// The instance `id` of `project`.
pub(crate) fn find<'a>(
    project: &'a Project,
    id: &InstanceId,
) -> Result<&'a FeatureInstance, CommandError> {
    project
        .instances
        .iter()
        .find(|i| i.id == *id)
        .ok_or_else(|| CommandError::UnknownInstance { id: id.clone() })
}

/// The instance `id` of `project`, to change.
pub(super) fn find_mut<'a>(
    project: &'a mut Project,
    id: &InstanceId,
) -> Result<&'a mut FeatureInstance, CommandError> {
    project
        .instances
        .iter_mut()
        .find(|i| i.id == *id)
        .ok_or_else(|| CommandError::UnknownInstance { id: id.clone() })
}

/// `ids` is not empty and every one exists.
pub(super) fn require_all(project: &Project, ids: &[InstanceId]) -> Result<(), CommandError> {
    if ids.is_empty() {
        return Err(CommandError::NothingSelected);
    }
    for id in ids {
        find(project, id)?;
    }
    Ok(())
}

/// None of `ids` is locked (capability 58), else the locked ones' names.
pub(super) fn require_unlocked(project: &Project, ids: &[InstanceId]) -> Result<(), CommandError> {
    let names: Vec<String> = ids
        .iter()
        .filter_map(|id| find(project, id).ok())
        .filter(|i| i.locked)
        .map(|i| i.name.clone())
        .collect();
    if names.is_empty() {
        Ok(())
    } else {
        Err(CommandError::Locked { names })
    }
}

/// The joint bounding box of `ids`' outlines in project space, mm.
///
/// # Errors
///
/// An unknown instance or definition, a transform that cannot place a
/// shape, or [`CommandError::NoShapes`] when no outline has a vertex.
pub(crate) fn bounds(project: &Project, ids: &[InstanceId]) -> Result<Rect, CommandError> {
    let mut joint: Option<Rect> = None;
    for id in ids {
        let instance = find(project, id)?;
        let definition = project
            .definitions
            .get(&instance.definition)
            .ok_or_else(|| CommandError::UnknownDefinition {
                instance: id.clone(),
                definition: instance.definition.clone(),
            })?;
        for profile in &definition.profiles {
            let placed = instance.transform.apply_polyline(profile)?;
            if let Some(rect) = placed.bounds() {
                joint = Some(match joint {
                    Some(so_far) => so_far.including(rect.min).including(rect.max),
                    None => rect,
                });
            }
        }
    }
    joint.ok_or(CommandError::NoShapes)
}

/// The centre of `rect`.
pub(crate) fn centre(rect: Rect) -> Point {
    Point::new(
        (rect.min.x + rect.max.x) / 2.0,
        (rect.min.y + rect.max.y) / 2.0,
    )
}

/// `delta` as a change about `about`: move the centre to the origin,
/// apply, move it back.
pub(crate) fn about(about: Point, delta: Transform) -> Transform {
    Transform::translate(-about.x, -about.y)
        .then(delta)
        .then(Transform::translate(about.x, about.y))
}

/// `project` with `change` applied after each of `ids`' transforms.
fn shift_all(project: &Project, ids: &[InstanceId], change: Transform) -> Project {
    let mut next = project.clone();
    for instance in &mut next.instances {
        if ids.contains(&instance.id) {
            instance.transform = instance.transform.then(change);
        }
    }
    next
}

/// Whether `id` places a mesh, and one whose sizes are locked together:
/// as `whole` says, or, with none said, a mesh scaled as a whole.
fn sized_whole(project: &Project, id: &InstanceId, whole: Option<&[InstanceId]>) -> bool {
    let mesh = find(project, id)
        .ok()
        .and_then(|instance| project.definitions.get(&instance.definition))
        .and_then(|definition| definition.model.as_ref())
        .and_then(|model| project.models.iter().find(|m| m.id == *model))
        .is_some_and(|model| matches!(model.shape, dc_project::ModelShape::Mesh(_)));
    mesh && whole.map_or_else(
        || dc_job::model::placement(project, id).is_ok_and(|placed| placed.is_even()),
        |whole| whole.contains(id),
    )
}

/// `TransformInstances` and `TransformSized`: `delta` about the
/// selection's bounding-box centre (capability 58). A scale reaches the
/// linked copies of the selection that are not in it (phase 6,
/// capability 127a): each takes the same change in definition space as
/// the first selected copy of its definition, composed before its own
/// transform, so it is scaled in its own frame about its own counterpart
/// of the point the selection was scaled about, and keeps its place,
/// turn and mirror side. Refused when one reached is locked. An even
/// scale also scales the height of each mesh whose sizes are locked
/// together, from its top (phase 7, capability 131): those of `whole`,
/// or, with none said, each that is scaled as a whole; a linked copy
/// reached takes that height after the command, as it takes any top and
/// bottom (`linked::share`).
pub(super) fn transform(
    project: &Project,
    ids: &[InstanceId],
    delta: Transform,
    whole: Option<&[InstanceId]>,
) -> Result<Project, CommandError> {
    require_all(project, ids)?;
    require_unlocked(project, ids)?;
    if !delta.coeffs().iter().all(|c| c.is_finite()) || delta.inverse().is_none() {
        return Err(CommandError::SingularTransform);
    }
    let pivot = centre(bounds(project, ids)?);
    let change = about(pivot, delta);
    let mut next = shift_all(project, ids, change);
    // A stretch is no placement for a shape that keeps its sizes: it
    // takes the stretch as new sizes, or refuses it (capability 84).
    // The sizes are its linked copies' too, whose tabs are re-seated.
    let mut stretched: Vec<DefinitionId> = Vec::new();
    if crate::shape::even_scale(delta).is_none() {
        for id in ids {
            let instance = find(project, id)?;
            let Some(stretched_to) = crate::shape::stretch(project, instance, delta, change)?
            else {
                continue;
            };
            find_mut(&mut next, id)?.transform = stretched_to.transform;
            if stretched.contains(&instance.definition) {
                continue;
            }
            stretched.push(instance.definition.clone());
            let copies: Vec<InstanceId> = project
                .instances
                .iter()
                .filter(|i| i.definition == instance.definition)
                .map(|i| i.id.clone())
                .collect();
            if let Some(definition) = next.definitions.get_mut(&instance.definition) {
                let old =
                    std::mem::replace(&mut definition.profiles, stretched_to.profiles.clone());
                definition.shape = Some(stretched_to.shape);
                super::shapes::reseat_tabs(&mut next, &copies, &old, &stretched_to.profiles);
            }
        }
    }
    let reached = if classify(delta) == TransformKind::Scale {
        scale_copies(project, &mut next, ids, change, &stretched)?
    } else {
        Vec::new()
    };
    // A change the shapes cannot take (an arc scaled unevenly, a reach
    // past the coordinate limit) is refused here rather than saved as a
    // project every generator rejects; `bounds` places each profile.
    bounds(&next, ids)?;
    if !reached.is_empty() {
        bounds(&next, &reached)?;
    }
    // `even_scale` is exactly 1 for a move, a turn and a mirror.
    let scaled = crate::shape::even_scale(delta).filter(|factor| (factor - 1.0).abs() > 0.0);
    if let Some(factor) = scaled {
        for id in ids {
            if sized_whole(project, id, whole) {
                next = dc_job::model::scale_height(&next, id, factor)?;
            }
        }
    }
    Ok(next)
}

/// The linked copies of `ids` that are not among them, in `next`, scaled
/// as the first of `ids` of their definition was by `change`, each in its
/// own frame (phase 6, capability 127a); those of a definition in
/// `stretched` took the stretch as new sizes already and stay where they
/// are. Returns them all.
///
/// # Errors
///
/// [`CommandError::Locked`] naming each locked one reached, and
/// [`CommandError::SingularTransform`] for a copy whose placement cannot
/// be undone.
fn scale_copies(
    project: &Project,
    next: &mut Project,
    ids: &[InstanceId],
    change: Transform,
    stretched: &[DefinitionId],
) -> Result<Vec<InstanceId>, CommandError> {
    let mut seen: Vec<&DefinitionId> = Vec::new();
    let mut reached = Vec::new();
    let mut locked = Vec::new();
    for id in ids {
        let lead = find(project, id)?;
        if seen.contains(&&lead.definition) {
            continue;
        }
        seen.push(&lead.definition);
        let copies: Vec<&FeatureInstance> = project
            .instances
            .iter()
            .filter(|i| i.definition == lead.definition && !ids.contains(&i.id))
            .collect();
        if copies.is_empty() {
            continue;
        }
        locked.extend(copies.iter().filter(|i| i.locked).map(|i| i.name.clone()));
        reached.extend(copies.iter().map(|i| i.id.clone()));
        if stretched.contains(&lead.definition) {
            continue;
        }
        // The change as the definition sees it: into the lead's
        // placement, the change, and back.
        let inverse = lead
            .transform
            .inverse()
            .ok_or(CommandError::SingularTransform)?;
        let local = lead.transform.then(change).then(inverse);
        for copy in copies {
            let placed = find_mut(next, &copy.id)?;
            placed.transform = local.then(copy.transform);
        }
    }
    if locked.is_empty() {
        Ok(reached)
    } else {
        Err(CommandError::Locked { names: locked })
    }
}

/// `CentreOnStock`: the selection's bounding box centred on the stock
/// (capability 61).
pub(super) fn centre_on_stock(
    project: &Project,
    ids: &[InstanceId],
) -> Result<Project, CommandError> {
    require_all(project, ids)?;
    require_unlocked(project, ids)?;
    let from = centre(bounds(project, ids)?);
    let to = Point::new(project.stock.width_mm / 2.0, project.stock.height_mm / 2.0);
    Ok(shift_all(
        project,
        ids,
        Transform::translate(to.x - from.x, to.y - from.y),
    ))
}

/// `FitStockToShapes`: the stock `init` would size round the visible
/// shapes and pictures with `margin_mm`, every instance and every picture shifted
/// alike so the shapes keep their places relative to each other and to
/// the pictures they were drawn over (capability 61): a trace stays on
/// its photo, and a Photo V-Carve stays where it was beside the shapes.
pub(super) fn fit_stock(project: &Project, margin_mm: f64) -> Result<Project, CommandError> {
    if !margin_mm.is_finite() || margin_mm < 0.0 {
        return Err(CommandError::InvalidValue {
            field: "margin_mm",
            value: margin_mm,
        });
    }
    let visible: Vec<InstanceId> = project
        .instances
        .iter()
        // Construction geometry is no part of what is cut.
        .filter(|i| i.visible && !i.construction)
        .map(|i| i.id.clone())
        .collect();
    // The visible pictures too, locked or not: the stock is fitted round
    // everything on it (the maintainer's testing, 2026-11-29: a photo
    // larger than its trace ran off the fitted stock).
    let pictures = project.bitmaps.iter().filter(|b| b.visible).map(|b| Rect {
        min: Point::new(b.x_mm, b.y_mm),
        max: Point::new(b.x_mm + b.width_mm, b.y_mm + b.height_mm),
    });
    let shapes = if visible.is_empty() {
        None
    } else {
        Some(bounds(project, &visible)?)
    };
    let Some(everything) = shapes
        .into_iter()
        .chain(pictures)
        .reduce(|joint, r| joint.including(r.min).including(r.max))
    else {
        return Err(CommandError::NoShapes);
    };
    let fit = dc_job::project_from::fit_stock(everything, margin_mm);
    let all: Vec<InstanceId> = project.instances.iter().map(|i| i.id.clone()).collect();
    let mut next = shift_all(project, &all, fit.shift);
    for bitmap in &mut next.bitmaps {
        let moved = fit.shift.apply(Point::new(bitmap.x_mm, bitmap.y_mm));
        bitmap.x_mm = moved.x;
        bitmap.y_mm = moved.y;
    }
    next.stock.width_mm = fit.width_mm;
    next.stock.height_mm = fit.height_mm;
    Ok(next)
}

/// `SetConstruction`: the flag set on each of `ids`. Marked, a shape
/// leaves every operation's targets and every Inlay's drawn `boundary`,
/// as a deleted one does: construction geometry is never cut (capability
/// 100). Unmarked, it is not put back.
pub(super) fn set_construction(
    project: &Project,
    ids: &[InstanceId],
    construction: bool,
) -> Result<Project, CommandError> {
    require_all(project, ids)?;
    let mut next = project.clone();
    let mut changed = false;
    for instance in &mut next.instances {
        if ids.contains(&instance.id) && instance.construction != construction {
            instance.construction = construction;
            changed = true;
        }
    }
    if !changed {
        return Err(CommandError::NothingToDo);
    }
    if construction {
        for operation in &mut next.operations {
            if let Some(targets) = super::operations::targets_mut(operation) {
                targets.retain(|t| !ids.contains(t));
            }
            if let dc_project::Operation::Inlay(inlay) = operation {
                inlay.boundary.retain(|shape| !ids.contains(shape));
            }
        }
    }
    Ok(next)
}

/// What a [`crate::Command::PlaceInstances`] step is named for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placing {
    /// Align.
    Align,
    /// Distribute.
    Distribute,
}

/// `PlaceInstances`: each instance's transform followed by its move.
/// The moves name every shape the step was asked of, those already in
/// place with no move, so the step is named for them all. Refused when
/// one is locked, or when a move leaves an outline no reader would take.
pub(super) fn place(
    project: &Project,
    moves: &[(InstanceId, Transform)],
) -> Result<Project, CommandError> {
    // A step that moves nothing is no step: the shapes were in place.
    if moves.iter().all(|(_, moved)| *moved == Transform::IDENTITY) {
        return Err(CommandError::NothingToDo);
    }
    let ids: Vec<InstanceId> = moves.iter().map(|(id, _)| id.clone()).collect();
    require_all(project, &ids)?;
    require_unlocked(project, &ids)?;
    let mut next = project.clone();
    for (id, moved) in moves {
        let instance = find_mut(&mut next, id)?;
        instance.transform = instance.transform.then(*moved);
    }
    bounds(&next, &ids)?;
    Ok(next)
}

/// `DuplicateInstances`: a copy of each, linked or with a definition of
/// its own as `link` says, offset by [`DUPLICATE_OFFSET_MM`], named
/// `<name> (2)` or the next free suffix, appended in selection order
/// (capability 59), and cut as its original is (phase 6, capability
/// 127a).
pub(super) fn duplicate(
    project: &Project,
    ids: &[InstanceId],
    link: super::CopyLink,
) -> Result<Project, CommandError> {
    require_all(project, ids)?;
    let mut next = project.clone();
    for id in ids {
        let original = find(project, id)?;
        let transform = original.transform.then(Transform::translate(
            DUPLICATE_OFFSET_MM,
            DUPLICATE_OFFSET_MM,
        ));
        super::copies::place_copy(&mut next, original, transform, link)?;
    }
    Ok(next)
}

/// `DeleteInstances`: the instances go, with their placed tabs, their
/// entries in every operation's targets and in every Inlay's drawn
/// `boundary`, any definition no instance uses after (capability 59),
/// and any model no definition names after.
/// The operations stay. An Inlay whose last boundary shape goes has its
/// band from its margin again, and validation asks for one that is unset.
pub(super) fn delete(project: &Project, ids: &[InstanceId]) -> Result<Project, CommandError> {
    require_all(project, ids)?;
    let mut next = project.clone();
    next.instances.retain(|i| !ids.contains(&i.id));
    next.tabs.retain(|t| !ids.contains(&t.instance));
    next.model_tabs.retain(|t| !ids.contains(&t.instance));
    for operation in &mut next.operations {
        if let Some(targets) = super::operations::targets_mut(operation) {
            targets.retain(|t| !ids.contains(t));
        }
        if let dc_project::Operation::Inlay(inlay) = operation {
            inlay.boundary.retain(|shape| !ids.contains(shape));
        }
    }
    let used: Vec<_> = next
        .instances
        .iter()
        .map(|i| i.definition.clone())
        .collect();
    next.definitions.retain(|id, _| used.contains(id));
    // A model goes with its last definition, as a definition goes with
    // its last instance (phase 7): nothing stays embedded that the
    // project no longer places.
    let placed: Vec<_> = next
        .definitions
        .values()
        .filter_map(|definition| definition.model.clone())
        .collect();
    next.models.retain(|model| placed.contains(&model.id));
    Ok(next)
}

/// `<prefix><n>` for the smallest `n` past every numbered id in `taken`,
/// from 1.
pub(crate) fn next_free_id(taken: &[&str], prefix: &str) -> String {
    let highest = taken
        .iter()
        .filter_map(|id| id.strip_prefix(prefix)?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", highest.saturating_add(1))
}

/// `<name> (2)`, or the next suffix no name in `taken` has; a name that
/// already carries a suffix counts from its base, so the copy of
/// `Oval (2)` is `Oval (3)`.
pub(crate) fn copy_name(taken: &[&str], name: &str) -> String {
    let base = strip_suffix(name);
    (2u32..)
        .map(|k| format!("{base} ({k})"))
        .find(|candidate| !taken.contains(&candidate.as_str()))
        .unwrap_or_else(|| format!("{base} (2)"))
}

/// `Oval (2)` → `Oval`; a name without a ` (n)` suffix as is.
fn strip_suffix(name: &str) -> &str {
    name.strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .filter(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        .map_or(name, |(base, _)| base)
}

/// What a transform does, for its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TransformKind {
    /// A translation.
    Move,
    /// A rotation (with or without a scale).
    Rotate,
    /// A scale along the axes.
    Scale,
    /// A reflection.
    Mirror,
    /// Anything else (a shear).
    Other,
}

/// Names `delta` by its linear part.
pub(super) fn classify(delta: Transform) -> TransformKind {
    let [a, b, c, d, _, _] = delta.coeffs();
    let is = |x: f64, y: f64| approx_eq(x, y, COEFFICIENT_TOLERANCE);
    if is(a, 1.0) && is(b, 0.0) && is(c, 0.0) && is(d, 1.0) {
        TransformKind::Move
    } else if a * d - b * c < 0.0 {
        TransformKind::Mirror
    } else if is(b, 0.0) && is(c, 0.0) {
        TransformKind::Scale
    } else if is(a, d) && is(b, -c) {
        TransformKind::Rotate
    } else {
        TransformKind::Other
    }
}

/// `“{name}”` for one instance, `{count} shapes` for several, as a label's
/// subject. An id the project does not have shows as the id.
pub(super) fn subject(strings: &Strings, project: &Project, ids: &[InstanceId]) -> String {
    match ids {
        [id] => {
            let name =
                find(project, id).map_or_else(|_| id.as_str().to_owned(), |i| i.name.clone());
            strings.fmt(StrKey::CommandSubjectOne, &[("name", &name)])
        }
        _ => strings.fmt(
            StrKey::CommandSubjectMany,
            &[("count", &ids.len().to_string())],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn copy_names_take_the_next_free_suffix() {
        assert_eq!(copy_name(&["Oval"], "Oval"), "Oval (2)");
        assert_eq!(copy_name(&["Oval", "Oval (2)"], "Oval"), "Oval (3)");
        assert_eq!(copy_name(&["Oval", "Oval (2)"], "Oval (2)"), "Oval (3)");
        assert_eq!(copy_name(&["x (a)"], "x (a)"), "x (a) (2)");
    }

    #[test]
    fn next_free_id_follows_the_highest() {
        assert_eq!(next_free_id(&["i1", "i7", "oval"], "i"), "i8");
        assert_eq!(next_free_id(&[], "i"), "i1");
    }

    #[test]
    fn transforms_are_named_by_their_linear_part() {
        assert_eq!(
            classify(Transform::translate(3.0, 4.0)),
            TransformKind::Move
        );
        assert_eq!(
            classify(Transform::rotate(FRAC_PI_2)),
            TransformKind::Rotate
        );
        assert_eq!(
            classify(Transform::rotate(0.3).then(Transform::scale(2.0, 2.0))),
            TransformKind::Rotate
        );
        assert_eq!(classify(Transform::scale(2.0, 0.5)), TransformKind::Scale);
        assert_eq!(classify(Transform::scale(-1.0, 1.0)), TransformKind::Mirror);
        assert_eq!(
            classify(Transform::mirror_x_about(5.0)),
            TransformKind::Mirror
        );
        assert_eq!(
            classify(Transform::from([1.0, 0.0, 0.5, 1.0, 0.0, 0.0])),
            TransformKind::Other
        );
    }

    #[test]
    fn a_change_about_a_point_leaves_that_point_fixed() {
        let pivot = Point::new(30.0, 20.0);
        let moved = about(pivot, Transform::rotate(FRAC_PI_2)).apply(pivot);
        assert!(approx_eq(moved.x, pivot.x, 1e-9) && approx_eq(moved.y, pivot.y, 1e-9));
    }
}
