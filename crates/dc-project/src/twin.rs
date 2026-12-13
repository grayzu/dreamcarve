// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What two twins share and what each keeps
//! (`docs/specs/phase-7/twins-and-through.md`, capabilities 188, 189 and
//! 194, S33; design addendum, "Twins: shared and own"). No upstream.
//!
//! The rule is read from an operation's serialized form, keys in
//! declaration order, so a setting added later is shared without anyone
//! listing it (acceptance 221):
//!
//! - **Own:** `id`, `name`, `enabled`, `face`, `twin`, `stop_after` (its
//!   stop, stop-after spec, capability 243), and a Profile's
//!   `tabs` (its tab request). Placed tabs are the project's, per side.
//! - **Copied with a change:** an open path's `side` `left` and `right`
//!   swap, so the twin cuts the same physical side of the line (a moved
//!   operation keeps its setting and cuts the other side, `side/turn.rs`);
//!   a Pocket's `rest_of` names the twin of the operation it names.
//! - **Shared:** every other key, as it is.

use crate::ids::OperationId;
use crate::model::{Operation, Project};
use serde_json::{Map, Value};

/// The keys each twin keeps for itself.
pub const OWN_KEYS: [&str; 6] = ["id", "name", "enabled", "face", "twin", "stop_after"];

/// A Profile's own key besides [`OWN_KEYS`]: its tab request.
const PROFILE_TABS: &str = "tabs";

/// Why an operation cannot have a twin, or one cannot be carried across.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TwinRefusal {
    /// A V-Carve, an Engrave or an Inlay: the twin would carve the
    /// drawing's mirror image on the back (capability 191).
    #[error(
        "a {kind} cannot have a twin: it would carve the drawing's mirror image on the other side"
    )]
    MirrorImage {
        /// The kind, in words.
        kind: &'static str,
    },
    /// A Photo V-Carve, which is cut from the top side only (160).
    #[error("a Photo V-Carve cannot have a twin: a picture is carved from the top side only")]
    Picture,
    /// A Pocket whose `rest_of` names an operation with no twin.
    #[error(
        "its rest machining follows `{rest_of}`, which has no twin on the other side: copy that first"
    )]
    RestOf {
        /// The operation it follows.
        rest_of: OperationId,
    },
    /// The two are not of one kind.
    #[error("`{a}` is a {a_kind} and `{b}` a {b_kind}: twins are of one kind")]
    Kinds {
        /// One.
        a: String,
        /// Its kind, in words.
        a_kind: &'static str,
        /// The other.
        b: String,
        /// Its kind, in words.
        b_kind: &'static str,
    },
    /// The serialized form could not be read back, which no model value
    /// does.
    #[error("the operation could not be copied: {0}")]
    Record(String),
}

/// The kind of `op` in words, as the window names it.
#[must_use]
pub const fn kind_words(op: &Operation) -> &'static str {
    match op {
        Operation::Profile(_) => "Profile",
        Operation::Pocket(_) => "Pocket",
        Operation::Drill(_) => "Drill",
        Operation::Bore(_) => "Bore",
        Operation::Engrave(_) => "Engrave",
        Operation::VCarve(_) => "V-Carve",
        Operation::Inlay(_) => "Inlay",
        Operation::PhotoVCarve(_) => "Photo V-Carve",
        Operation::SurfaceRough(_) => "Surface Rough",
        Operation::SurfaceFinish(_) => "Surface Finish",
    }
}

/// `Ok` when `op` is of a kind that may have a twin (capability 191):
/// Surface Rough, Surface Finish, Profile, Pocket, Drill and Bore.
///
/// # Errors
///
/// [`TwinRefusal::MirrorImage`] for a V-Carve, an Engrave or an Inlay;
/// [`TwinRefusal::Picture`] for a Photo V-Carve.
pub const fn may_have_twin(op: &Operation) -> Result<(), TwinRefusal> {
    match op {
        Operation::Profile(_)
        | Operation::Pocket(_)
        | Operation::Drill(_)
        | Operation::Bore(_)
        | Operation::SurfaceRough(_)
        | Operation::SurfaceFinish(_) => Ok(()),
        Operation::Engrave(_) | Operation::VCarve(_) | Operation::Inlay(_) => {
            Err(TwinRefusal::MirrorImage {
                kind: kind_words(op),
            })
        }
        Operation::PhotoVCarve(_) => Err(TwinRefusal::Picture),
    }
}

/// `op`'s serialized form.
fn record(op: &Operation) -> Result<Map<String, Value>, TwinRefusal> {
    match serde_json::to_value(op) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(TwinRefusal::Record("not an object".to_owned())),
        Err(e) => Err(TwinRefusal::Record(e.to_string())),
    }
}

/// Whether `key` of an operation of `kind` is each twin's own.
fn is_own(kind: &str, key: &str) -> bool {
    OWN_KEYS.contains(&key) || (kind == "profile" && key == PROFILE_TABS)
}

/// `op`'s shared settings as its file holds them, keys in declaration
/// order, nothing mapped: what an edit of a twin is told by.
#[must_use]
pub fn shared_settings(op: &Operation) -> Map<String, Value> {
    let kind = op.kind();
    record(op)
        .map(|map| {
            map.into_iter()
                .filter(|(key, _)| !is_own(kind, key))
                .collect()
        })
        .unwrap_or_default()
}

/// The twin of `id` in `project`: the operation `id` names, if any.
#[must_use]
pub fn twin_of<'p>(project: &'p Project, id: &OperationId) -> Option<&'p Operation> {
    let op = project.operations.iter().find(|o| o.id() == id)?;
    let twin = op.twin()?;
    project.operations.iter().find(|o| o.id() == twin)
}

/// `onto` with `from`'s shared settings and its own (capability 189):
/// Left and Right swapped, and a Pocket's `rest_of` naming the twin, in
/// `project`, of the operation `from`'s names.
///
/// # Errors
///
/// [`TwinRefusal::Kinds`] when they are not of one kind,
/// [`TwinRefusal::RestOf`] for a `rest_of` whose operation has no twin.
pub fn carried(
    project: &Project,
    from: &Operation,
    onto: &Operation,
) -> Result<Operation, TwinRefusal> {
    if from.kind() != onto.kind() {
        return Err(TwinRefusal::Kinds {
            a: from.name().to_owned(),
            a_kind: kind_words(from),
            b: onto.name().to_owned(),
            b_kind: kind_words(onto),
        });
    }
    let kind = from.kind();
    let source = record(from)?;
    let target = record(onto)?;
    let mut out = Map::new();
    // In the declaration order the source's keys have, the own keys
    // from the target.
    for (key, value) in &source {
        if is_own(kind, key) {
            if let Some(own) = target.get(key) {
                out.insert(key.clone(), own.clone());
            }
            continue;
        }
        out.insert(key.clone(), across(project, key, value)?);
    }
    // An own key the source leaves out (`face` on the top, `twin`).
    for (key, value) in &target {
        if is_own(kind, key) && !out.contains_key(key) {
            out.insert(key.clone(), value.clone());
        }
    }
    serde_json::from_value(Value::Object(out)).map_err(|e| TwinRefusal::Record(e.to_string()))
}

/// The value `value` of shared key `key` as the twin holds it.
fn across(project: &Project, key: &str, value: &Value) -> Result<Value, TwinRefusal> {
    match (key, value) {
        ("side", Value::String(side)) => Ok(Value::from(match side.as_str() {
            "left" => "right",
            "right" => "left",
            other => other,
        })),
        ("rest_of", Value::String(id)) => {
            let rest_of = OperationId::new(id.clone());
            twin_of(project, &rest_of)
                .map(|twin| Value::from(twin.id().as_str()))
                .ok_or(TwinRefusal::RestOf { rest_of })
        }
        _ => Ok(value.clone()),
    }
}

/// The shared keys whose values differ between `a` and `b`, twins in
/// `project`, in declaration order: what `b` would take from `a`.
/// Empty when they agree. A `rest_of` that cannot be named across is a
/// difference.
#[must_use]
pub fn differences(project: &Project, a: &Operation, b: &Operation) -> Vec<String> {
    if a.kind() != b.kind() {
        return vec!["kind".to_owned()];
    }
    let (Ok(source), Ok(target)) = (record(a), record(b)) else {
        return Vec::new();
    };
    let kind = a.kind();
    let mut out = Vec::new();
    for (key, value) in &source {
        if is_own(kind, key) {
            continue;
        }
        let wanted = across(project, key, value).ok();
        if wanted.as_ref() != target.get(key) {
            out.push(key.clone());
        }
    }
    for key in target.keys() {
        if !is_own(kind, key) && !source.contains_key(key) {
            out.push(key.clone());
        }
    }
    out
}

/// The first shared setting in which `a` and `b`, twins in `project`,
/// differ; `None` when they agree (`twin_differs`, capability 194).
#[must_use]
pub fn first_difference(project: &Project, a: &Operation, b: &Operation) -> Option<String> {
    differences(project, a, b).into_iter().next()
}

#[cfg(test)]
mod tests;
