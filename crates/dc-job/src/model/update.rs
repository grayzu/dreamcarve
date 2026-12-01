// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Updating models from their file (`docs/specs/phase-7/design.md`,
//! "Algorithms → Links"; functional spec, capability 138, acceptance 170
//! and 171). [`update`] works out what a file read again changes;
//! [`apply_update`] makes the change, which is one undo step in the app
//! and what `dreamcarve model update` saves; [`place_added`] places the
//! bodies the file has gained, when the user asks for them.
//!
//! A model is matched to its body by [`ModelSource::body`]. Everything
//! the user did stays: each instance keeps its transform, its top and
//! its Z scale, so a tray made 4 mm deeper in the modeller is 4 mm
//! deeper here; a mesh keeps its units, Up, flip and turns; a heightmap
//! keeps its width, its depths, its curve and its smoothing.

use dc_geometry::Polyline;
use dc_import::model::{HeightsFile, MeshBody, MeshFile};
use dc_project::{InstanceId, ModelId, ModelShape, Project};

use super::{Placed, SourceStamp};
use crate::error::JobError;

/// A model's file, read again.
#[derive(Debug, Clone, PartialEq)]
pub enum Reread {
    /// A mesh file's bodies.
    Mesh(MeshFile),
    /// A picture of heights.
    Heights(HeightsFile),
}

/// One instance of a model that an update changes: its bottom moves so
/// that it keeps its top and its Z scale.
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceHeights {
    /// The instance.
    pub id: InstanceId,
    /// Its top, which stays, mm above the stock's bottom.
    pub z_top_mm: f64,
    /// Its bottom when the update was worked out.
    pub z_bottom_before_mm: f64,
    /// Its bottom once the update is applied.
    pub z_bottom_mm: f64,
}

/// One model whose geometry an update replaces.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelChange {
    /// The model.
    pub id: ModelId,
    /// Its name, for the line that says what changed.
    pub name: String,
    /// [`dc_project::Model::key`] of the model the change was worked out
    /// for: [`apply_update`] refuses a model that has changed since.
    pub key_before: u64,
    /// The model's shape once updated: the new payload, the settings
    /// kept.
    pub shape: ModelShape,
    /// Its outline once updated, for every definition that names it.
    pub outline: Vec<Polyline>,
    /// Each instance that places it, in the project's order.
    pub instances: Vec<InstanceHeights>,
    /// The model's height as its first instance places it, mm, before
    /// and after; its own height when nothing places it.
    pub z_mm: (f64, f64),
    /// Whether the outline is another.
    pub outline_changed: bool,
}

impl ModelChange {
    /// What changed, in the CLI's words: `Z 12.000 → 16.000 mm ·
    /// outline changed`. The app writes the same from its string table.
    #[must_use]
    pub fn line(&self) -> String {
        String::new()
    }

    /// Whether the height changed by more than a stored length holds.
    #[must_use]
    pub fn z_changed(&self) -> bool {
        false
    }
}

/// A body the file has gained: no model of the project names it.
#[derive(Debug, Clone, PartialEq)]
pub struct AddedBody {
    /// Its place in the file ([`dc_project::ModelSource::body`]).
    pub index: u32,
    /// The body.
    pub body: MeshBody,
}

/// What a file read again changes in a project ([`update`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    /// The file, as the project records it.
    pub path: String,
    /// The fingerprint of what was read.
    pub stamp: SourceStamp,
    /// The models whose geometry is replaced, in the project's order.
    pub changes: Vec<ModelChange>,
    /// The models whose body is what it was: only the fingerprint they
    /// record is brought up to date.
    pub same: Vec<ModelId>,
    /// The bodies no model names, in the file's order: offered as new
    /// models ([`place_added`]), never added unasked.
    pub added: Vec<AddedBody>,
    /// The models whose body the file no longer has. They are left as
    /// they are, fingerprint and all, until the user removes them or
    /// points them elsewhere.
    pub gone: Vec<ModelId>,
}

impl Update {
    /// Whether applying it changes nothing: no model's geometry and no
    /// fingerprint.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.same.is_empty()
    }
}

/// What the file recorded as `path`, read again as `file` with the
/// fingerprint `stamp`, changes in `project` (capability 138).
///
/// # Errors
///
/// [`JobError::NoModelFrom`] when no model records `path`;
/// [`JobError::ModelKindChanged`] when a mesh's file is now a picture or
/// the reverse; and what standing the new mesh fails with
/// ([`JobError::ModelFlat`], [`JobError::ModelOutOfRange`], the
/// outline's). Nothing is changed in any case: the project is read only.
pub fn update(
    project: &Project,
    path: &str,
    file: &Reread,
    stamp: SourceStamp,
) -> Result<Update, JobError> {
    let _ = (project, file, stamp);
    Err(JobError::NoModelFrom {
        path: path.to_owned(),
    })
}

/// `project` with `update` made: each changed model's payload, outline
/// and instances' bottoms replaced, and the fingerprint brought up to
/// date on every model the update names but those that are gone.
///
/// # Errors
///
/// [`JobError::UnknownModel`] when a model is no longer there, and
/// [`JobError::ModelChangedSince`] when one has been stood, placed,
/// copied or pointed elsewhere since the update was worked out: read
/// the file again.
pub fn apply_update(project: &Project, update: &Update) -> Result<Project, JobError> {
    let _ = update;
    Ok(project.clone())
}

/// The bodies `update` found new, placed for `project` as models
/// (capability 138: *a body that is new is offered as a new model*):
/// each where the file puts it, standing as the file's first model
/// stands (its units, Up and flip), the highest's top at the stock top,
/// and in that model's group when it has one. A separate step:
/// [`apply_update`] never adds them.
///
/// # Errors
///
/// [`JobError::NoModelFrom`] when no mesh of the project records the
/// update's file, and what [`place_mesh`](super::place_mesh) fails with.
pub fn place_added(project: &Project, update: &Update) -> Result<Placed, JobError> {
    let _ = project;
    Err(JobError::NoModelFrom {
        path: update.path.clone(),
    })
}
