// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! *On the model's surface* in the editor (carved-inlay addendum,
//! capability 213; slice 58): an Inlay's group of its own and a
//! V-Carve's switch.
//!
//! Turned on, the carve names the models under its design (205: "the
//! panel fills in every model under the design"); a project with one
//! model names it, and the models' list is shown only when there is a
//! choice ([`picks_models`]). The Inlay's group has the lines
//! [`surface_lines`] reads from the facts generation found
//! ([`dc_job::SurfaceFacts`]): the pocket floor's depth range, the
//! steepest slope under the design against what the bit can follow, the
//! male board needed and how far the plug's back stands above the stock
//! top once seated.

use dc_geometry::Rect;
use dc_project::{InstanceId, Operation, Project};
use serde_json::Value;

use super::Note;
use super::fields::{self, FieldKind, Row};
use crate::command::Command;
use crate::error::CommandError;
use crate::strings::{StrKey, Strings};

/// The models a carve's list offers: the project's instances that are a
/// model's, in file order, by id and name.
#[must_use]
pub fn offered_models(project: &Project) -> Vec<(InstanceId, String)> {
    project
        .instances
        .iter()
        .filter(|instance| super::surface::is_model(project, &instance.id))
        .map(|instance| (instance.id.clone(), instance.name.clone()))
        .collect()
}

/// Whether the models' list is shown: the project has more than one
/// model to choose from. With one, turning the surface on names it.
#[must_use]
pub fn picks_models(project: &Project) -> bool {
    offered_models(project).len() > 1
}

/// Whether boxes `a` and `b` overlap or touch.
fn overlaps(a: Rect, b: Rect) -> bool {
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

/// The models under `op`'s design: those whose outline's box meets the
/// targets' box, in file order; with none, the project's one model, or
/// every model when it has several (the carve is then refused off the
/// model, under the switch, until the list is narrowed).
#[must_use]
pub fn models_under(project: &Project, op: &Operation) -> Vec<InstanceId> {
    let offered: Vec<InstanceId> = offered_models(project)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let design = crate::items::bounds(project, op.targets(), &[]);
    let under: Vec<InstanceId> = offered
        .iter()
        .filter(|id| {
            design
                .zip(crate::items::bounds(
                    project,
                    std::slice::from_ref(*id),
                    &[],
                ))
                .is_some_and(|(d, m)| overlaps(d, m))
        })
        .cloned()
        .collect();
    if under.is_empty() { offered } else { under }
}

/// The models `row` (an Inlay's `surface.models`, a V-Carve's
/// `surface_models`) holds in `op`, as the file lists them.
#[must_use]
pub fn models(op: &Operation, row: &Row) -> Vec<InstanceId> {
    fields::record(op)
        .ok()
        .and_then(|record| fields::get(&record, row.key).cloned())
        .and_then(|value| {
            value.as_array().map(|ids| {
                ids.iter()
                    .filter_map(Value::as_str)
                    .map(InstanceId::new)
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// What the models' list shows as chosen: *None*, the one model's name,
/// or `2 models · lens, base`.
#[must_use]
pub fn models_text(project: &Project, strings: &Strings, op: &Operation, row: &Row) -> String {
    let names: Vec<String> = models(op, row)
        .iter()
        .map(|id| {
            project
                .instances
                .iter()
                .find(|i| i.id == *id)
                .map_or_else(|| id.to_string(), |i| i.name.clone())
        })
        .collect();
    match names.as_slice() {
        [] => strings.get(StrKey::EditorShapesNone).to_owned(),
        [one] => one.clone(),
        many => strings.fmt(
            StrKey::EditorTargetsMany,
            &[
                ("count", &many.len().to_string()),
                ("names", &many.join(", ")),
            ],
        ),
    }
}

/// Whether `kind` is a list of models.
const fn lists_models(kind: FieldKind) -> bool {
    matches!(kind, FieldKind::ModelList | FieldKind::SurfaceSwitch)
}

/// `row`'s list holding `ids`, each once and in order, as one command;
/// `None` when it holds them already.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] for a row that lists no models, an id
/// the project does not have or one that is not a model's, naming it;
/// and when the file refuses the record. Nothing is written then.
pub fn set_models(
    project: &Project,
    strings: &Strings,
    op: &Operation,
    row: &Row,
    ids: &[InstanceId],
) -> Result<Option<Command>, CommandError> {
    let refused = |reason: String| CommandError::FieldRefused {
        field: row.key.to_owned(),
        reason,
    };
    if !lists_models(row.kind) {
        return Err(refused("it does not list models".to_owned()));
    }
    let mut list: Vec<InstanceId> = Vec::with_capacity(ids.len());
    for id in ids {
        if !super::surface::is_model(project, id) {
            return Err(refused(
                strings.fmt(StrKey::EditorSurfaceNotModel, &[("name", id.as_str())]),
            ));
        }
        if !list.contains(id) {
            list.push(id.clone());
        }
    }
    if models(op, row) == list {
        return Ok(None);
    }
    let value = Value::Array(list.iter().map(|id| Value::from(id.as_str())).collect());
    fields::set(op, row.key, value).map(|next| Some(Command::UpdateOperation(next)))
}

/// A tick on model `id` in `row`'s list: in when it was out, out when
/// it was in.
///
/// # Errors
///
/// As [`set_models`].
pub fn toggle_model(
    project: &Project,
    strings: &Strings,
    op: &Operation,
    row: &Row,
    id: &InstanceId,
) -> Result<Option<Command>, CommandError> {
    let mut list = models(op, row);
    if list.contains(id) {
        list.retain(|other| other != id);
    } else {
        list.push(id.clone());
    }
    set_models(project, strings, op, row, &list)
}

/// The lines under an Inlay's *On the model's surface* (capability
/// 213), from what generating it found ([`dc_job::SurfaceFacts`]): the
/// pocket's floor, the steepest slope against the bit's limit (an alert
/// past it), the male board needed and where the plug's back stands
/// once seated. Empty for another kind, off the surface, or before its
/// result is in.
#[must_use]
pub fn surface_lines(app: &crate::App, strings: &Strings, op: &Operation) -> Vec<Note> {
    let Operation::Inlay(inlay) = op else {
        return Vec::new();
    };
    if inlay.surface.is_none() {
        return Vec::new();
    }
    let Some(facts) = app
        .generation()
        .result(op.id())
        .and_then(|result| result.surface.as_ref())
    else {
        return Vec::new();
    };
    surface_notes(app.project(), strings, facts)
}

/// [`surface_lines`] of `facts`, in `project`'s display units.
#[must_use]
pub fn surface_notes(
    project: &Project,
    strings: &Strings,
    facts: &dc_job::SurfaceFacts,
) -> Vec<Note> {
    let u = project.display_units;
    let length = |mm: f64| super::length_text(mm, u);
    let mut lines = vec![
        Note {
            text: strings.fmt(
                StrKey::EditorSurfaceFloor,
                &[
                    ("from", &length(facts.floor_mm.0)),
                    ("to", &length(facts.floor_mm.1)),
                ],
            ),
            alert: false,
        },
        Note {
            text: strings.fmt(
                StrKey::EditorSurfaceSlope,
                &[
                    ("slope", &format!("{:.0}", facts.steepest_deg)),
                    ("limit", &format!("{:.0}", facts.limit_deg)),
                ],
            ),
            alert: facts.steepest_deg > facts.limit_deg,
        },
    ];
    if let Some(male) = &facts.male {
        lines.push(Note {
            text: strings.fmt(
                StrKey::EditorSurfaceMaleBoard,
                &[
                    ("width", &length(male.width_mm)),
                    ("height", &length(male.height_mm)),
                    ("thickness", &length(male.thickness_mm)),
                ],
            ),
            alert: male.too_thin,
        });
        if let Some(back_mm) = male.back_above_mm {
            lines.push(Note {
                text: strings.fmt(
                    StrKey::EditorSurfacePlugBack,
                    &[("above", &length(back_mm))],
                ),
                alert: false,
            });
        }
    }
    lines
}
