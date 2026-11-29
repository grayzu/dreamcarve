// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Shapes and pictures selected together (functional spec, capability
//! 58b; added 2026-11-29, after the maintainer's testing: "Shapes and
//! pictures cannot be selected together. A user should be able to select
//! them all and modify them together."). The selection is
//! [`crate::Selection::Mixed`]; here is what acts on both kinds at once.
//!
//! Each change is one [`Command::Together`] of the commands each kind
//! already has, so a lock, a footprint past the coordinate limit or an
//! unknown id is refused exactly as it is for one kind alone, and the
//! whole step is refused with it. With one kind alone every function
//! here gives that kind's own command, so the window can call them for
//! any selection of shapes and pictures.
//!
//! - A drag, a nudge or a typed X or Y is [`move_by`]: everything by one
//!   distance.
//! - Properties shows the joint box of the shapes' outlines and the
//!   pictures' footprints ([`placement`]), X and Y the Origin's point of
//!   it as for shapes. W and H are read-only ([`read_only`]): a picture
//!   keeps its proportions and is resized about its own centre
//!   (capability 56), so no one scale of the box keeps the pictures
//!   where they sit among the shapes; several pictures have read-only W
//!   and H for the same reason.
//! - Delete, Hide, Show and Lock are [`menu_command`] and
//!   [`toggle_locked`].
//! - Select All is [`select_all`]: the visible shapes and the visible
//!   pictures that are not locked, since a locked picture is a backdrop
//!   no click or marquee takes either (phase 5, capability 101).
//! - The Arrange actions are [`crate::arrange::arrange_items`].

use dc_geometry::{Rect, Transform, approx_eq};
use dc_project::{BitmapId, InstanceId, Operation, Project};

use crate::command::{Command, selection_bounds};
use crate::error::CommandError;
use crate::origin::Origin;
use crate::properties::{Edit, Field, Placement};
use crate::selection::Selection;
use crate::strings::{StrKey, Strings};
use crate::tree::MenuItem;

/// A move shorter than this on both axes, mm, moves nothing.
const NO_MOVE_MM: f64 = 1e-9;

/// The joint box of the shapes `instances`' outlines and the pictures
/// `bitmaps`' footprints, mm; `None` when neither has a box.
#[must_use]
pub fn bounds(project: &Project, instances: &[InstanceId], bitmaps: &[BitmapId]) -> Option<Rect> {
    let shapes = (!instances.is_empty())
        .then(|| selection_bounds(project, instances).ok())
        .flatten();
    let pictures = crate::pictures::bounds(project, bitmaps);
    match (shapes, pictures) {
        (Some(a), Some(b)) => Some(a.including(b.min).including(b.max)),
        (one, other) => one.or(other),
    }
}

/// What the Properties panel shows of the shapes `instances` and the
/// pictures `bitmaps` together: their joint box, how many there are, and
/// their eyes and padlocks read as one (`None` where they differ). A
/// picture never turns, so a rotation is read only when every shape has
/// none. *Targeted by* names the operations that cut a shape and the
/// Photo V-Carves that carve a picture, in project order. `None` when
/// nothing has a box.
#[must_use]
pub fn placement(
    project: &Project,
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
) -> Option<Placement> {
    let bounds = bounds(project, instances, bitmaps)?;
    let shapes: Vec<_> = project
        .instances
        .iter()
        .filter(|i| instances.contains(&i.id))
        .collect();
    let pictures: Vec<_> = project
        .bitmaps
        .iter()
        .filter(|b| bitmaps.contains(&b.id))
        .collect();
    let flags: Vec<(bool, bool)> = shapes
        .iter()
        .map(|i| (i.visible, i.locked))
        .chain(pictures.iter().map(|b| (b.visible, b.locked)))
        .collect();
    let rotation_deg = crate::properties::placement(project, instances)
        .map_or(Some(0.0), |p| p.rotation_deg)
        .filter(|deg| approx_eq(*deg, 0.0, 1e-6));
    Some(Placement {
        bounds,
        count: flags.len(),
        rotation_deg,
        visible: crate::mixed::common_bool(&flags, |(visible, _)| Some(*visible)),
        locked: crate::mixed::common_bool(&flags, |(_, locked)| Some(*locked)),
        any_locked: flags.iter().any(|(_, locked)| *locked),
        targeted_by: project
            .operations
            .iter()
            .filter(|op| {
                op.targets().iter().any(|t| instances.contains(t))
                    || matches!(op, Operation::PhotoVCarve(photo) if bitmaps.contains(&photo.image))
            })
            .map(|op| op.name().to_owned())
            .collect(),
    })
}

/// Whether `field` is read-only for shapes and pictures together: every
/// field while one of them is locked, as for one kind (capability 58);
/// and W and H always, since a picture keeps its proportions and is
/// resized about its own centre, so the two are not scaled as one
/// (capability 58b).
#[must_use]
pub const fn read_only(placement: &Placement, field: Field) -> bool {
    placement.any_locked || matches!(field, Field::W | Field::H)
}

/// The panel's title: *Properties · 2 shapes and 1 picture*.
#[must_use]
pub fn title(strings: &Strings, instances: &[InstanceId], bitmaps: &[BitmapId]) -> String {
    strings.fmt(
        StrKey::PlacementTitleItems,
        &[
            ("shapes", &instances.len().to_string()),
            ("pictures", &bitmaps.len().to_string()),
        ],
    )
}

/// The first locked thing among the shapes `instances` and the pictures
/// `bitmaps`, as the refusal a move of them would give: the shapes'
/// [`CommandError::Locked`], else the pictures'
/// [`CommandError::PictureLocked`], each naming every locked one in
/// selection order. What a drag on the Viewport is refused with before
/// it starts.
#[must_use]
pub fn refusal(
    project: &Project,
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
) -> Option<CommandError> {
    let shapes: Vec<String> = instances
        .iter()
        .filter_map(|id| project.instances.iter().find(|i| i.id == *id))
        .filter(|i| i.locked)
        .map(|i| i.name.clone())
        .collect();
    if !shapes.is_empty() {
        return Some(CommandError::Locked { names: shapes });
    }
    let pictures: Vec<String> = bitmaps
        .iter()
        .filter_map(|id| project.bitmaps.iter().find(|b| b.id == *id))
        .filter(|b| b.locked)
        .map(|b| b.name.clone())
        .collect();
    (!pictures.is_empty()).then_some(CommandError::PictureLocked { names: pictures })
}

/// The steps that move the shapes `instances` and the pictures
/// `bitmaps` by (`dx_mm`, `dy_mm`): each kind's own move, one for each
/// kind that has some.
pub(crate) fn move_steps(
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
    dx_mm: f64,
    dy_mm: f64,
) -> Vec<Command> {
    let mut steps = Vec::new();
    if !instances.is_empty() {
        steps.push(Command::TransformInstances {
            ids: instances.to_vec(),
            delta: Transform::translate(dx_mm, dy_mm),
        });
    }
    if !bitmaps.is_empty() {
        steps.push(Command::MoveBitmaps {
            ids: bitmaps.to_vec(),
            dx_mm,
            dy_mm,
        });
    }
    steps
}

/// The shapes `instances` and the pictures `bitmaps` moved by
/// (`dx_mm`, `dy_mm`) as one command: where a drag on the Viewport
/// ended, an arrow key's nudge, a typed X or Y. Both kinds are one
/// [`Command::Together`], *Move “Oval” and “gradient”*; the pictures
/// alone are [`crate::pictures::move_by`]'s `MoveBitmaps`, and the shapes
/// alone one `TransformInstances`.
///
/// # Errors
///
/// What the move would be refused with, found before it runs so the
/// status bar can say why: [`CommandError::NothingSelected`],
/// [`CommandError::NothingToDo`] for no distance (no undo step), a lock
/// ([`refusal`]), an unknown id, a distance that is not finite, a
/// footprint or an outline moved past the coordinate limit.
pub fn move_by(
    project: &Project,
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
    dx_mm: f64,
    dy_mm: f64,
) -> Result<Command, CommandError> {
    match (instances.is_empty(), bitmaps.is_empty()) {
        (true, true) => return Err(CommandError::NothingSelected),
        (true, false) => return crate::pictures::move_by(project, bitmaps, dx_mm, dy_mm),
        (false, true) => {
            return Ok(Command::TransformInstances {
                ids: instances.to_vec(),
                delta: Transform::translate(dx_mm, dy_mm),
            });
        }
        (false, false) => {}
    }
    if let Some(locked) = refusal(project, instances, bitmaps) {
        return Err(locked);
    }
    if approx_eq(dx_mm, 0.0, NO_MOVE_MM) && approx_eq(dy_mm, 0.0, NO_MOVE_MM) {
        return Err(CommandError::NothingToDo);
    }
    let command = Command::Together {
        verb: StrKey::CommandLabelMove,
        instances: instances.to_vec(),
        bitmaps: bitmaps.to_vec(),
        steps: move_steps(instances, bitmaps, dx_mm, dy_mm),
    };
    command.apply(project)?;
    Ok(command)
}

/// The command `edit`, typed into Properties, makes for the shapes
/// `instances` and the pictures `bitmaps` together: X or Y puts
/// `origin`'s point of their joint box there and moves everything with
/// it ([`move_by`]), as a typed X or Y does for shapes
/// ([`crate::properties::edit_about`]).
///
/// # Errors
///
/// As [`move_by`], with [`CommandError::NothingToDo`] when the value is
/// the current one; [`CommandError::FieldRefused`] for W or H, which
/// [`read_only`] says are not typed; [`CommandError::NoShapes`] when
/// nothing has a box.
pub fn edit(
    project: &Project,
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
    edit: Edit,
    origin: Origin,
) -> Result<Command, CommandError> {
    let at = origin.point(bounds(project, instances, bitmaps).ok_or(CommandError::NoShapes)?);
    let (dx_mm, dy_mm) = match edit {
        Edit::X { mm } => (mm - at.x, 0.0),
        Edit::Y { mm } => (0.0, mm - at.y),
        Edit::W { .. } | Edit::H { .. } => {
            let field = if matches!(edit, Edit::W { .. }) {
                "width"
            } else {
                "height"
            };
            return Err(CommandError::FieldRefused {
                field: field.to_owned(),
                reason: "shapes and pictures are selected together, and a picture keeps its \
                         proportions: select only shapes to scale them, or one picture to \
                         resize it"
                    .to_owned(),
            });
        }
    };
    move_by(project, instances, bitmaps, dx_mm, dy_mm)
}

/// The verb of `item`'s undo step, for the items [`menu_command`] acts on
/// both kinds with.
const fn verb(item: MenuItem) -> Option<StrKey> {
    match item {
        MenuItem::Hide => Some(StrKey::CommandLabelHide),
        MenuItem::Show => Some(StrKey::CommandLabelShow),
        MenuItem::Lock => Some(StrKey::CommandLabelLock),
        MenuItem::Unlock => Some(StrKey::CommandLabelUnlock),
        MenuItem::Delete => Some(StrKey::CommandLabelDelete),
        _ => None,
    }
}

/// The command `item` runs on the shapes `instances` and the pictures
/// `bitmaps` together: Hide, Show, Lock, Unlock and Delete, each one
/// [`Command::Together`] of both kinds' own (*Delete “Oval” and
/// “gradient”*). With one kind alone it is that kind's own menu command
/// ([`crate::tree::menu_command`], [`crate::tree::bitmap_menu_command`]);
/// with both, `None` for an item only one kind has (Duplicate, Group:
/// the window gives those the shapes).
#[must_use]
pub fn menu_command(
    project: &Project,
    item: MenuItem,
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
) -> Option<Command> {
    if bitmaps.is_empty() {
        return crate::tree::menu_command(project, item, instances);
    }
    if instances.is_empty() {
        return crate::tree::bitmap_menu_command(project, item, bitmaps);
    }
    let verb = verb(item)?;
    let shapes = crate::tree::menu_command(project, item, instances)?;
    let pictures = crate::tree::bitmap_menu_command(project, item, bitmaps)?;
    Some(Command::Together {
        verb,
        instances: instances.to_vec(),
        bitmaps: bitmaps.to_vec(),
        steps: vec![shapes, pictures],
    })
}

/// The padlock's key, L, on shapes and pictures together: unlock them
/// all when every one is locked, else lock them all; one step.
#[must_use]
pub fn toggle_locked(
    project: &Project,
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
) -> Option<Command> {
    let every = project
        .instances
        .iter()
        .filter(|i| instances.contains(&i.id))
        .all(|i| i.locked)
        && project
            .bitmaps
            .iter()
            .filter(|b| bitmaps.contains(&b.id))
            .all(|b| b.locked);
    let item = if every {
        MenuItem::Unlock
    } else {
        MenuItem::Lock
    };
    menu_command(project, item, instances, bitmaps)
}

/// The locked note's *Unlock* for shapes and pictures together: one step
/// unlocking the locked ones of each; `None` when none is locked.
#[must_use]
pub fn unlock(
    project: &Project,
    instances: &[InstanceId],
    bitmaps: &[BitmapId],
) -> Option<Command> {
    let shapes: Vec<InstanceId> = project
        .instances
        .iter()
        .filter(|i| instances.contains(&i.id) && i.locked)
        .map(|i| i.id.clone())
        .collect();
    let pictures: Vec<BitmapId> = project
        .bitmaps
        .iter()
        .filter(|b| bitmaps.contains(&b.id) && b.locked)
        .map(|b| b.id.clone())
        .collect();
    menu_command(project, MenuItem::Unlock, &shapes, &pictures)
}

/// **Select All** (Ctrl/⌘ A; capability 58b): every visible shape and
/// every visible picture that is not locked, in file order. A locked
/// picture is a backdrop, which a click and a marquee do not take either
/// (phase 5, capability 101), and a selection that held one would refuse
/// every move it was made for. Nothing when there is neither.
#[must_use]
pub fn select_all(project: &Project) -> Selection {
    Selection::of_items(
        project
            .instances
            .iter()
            .filter(|i| i.visible)
            .map(|i| i.id.clone())
            .collect(),
        project
            .bitmaps
            .iter()
            .filter(|b| b.visible && !b.locked)
            .map(|b| b.id.clone())
            .collect(),
    )
}
