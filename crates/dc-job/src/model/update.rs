// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Updating models from their file (`docs/specs/phase-7/design.md`,
//! "Algorithms → Links"; functional spec, capability 138, acceptance 170
//! and 171). [`update`] works out what a file read again changes;
//! [`apply_update`] makes the change, which is one undo step in the app
//! and what `dreamcarve model update` saves; [`place_added`] places the
//! bodies the file has gained, when the user asks for them.
//!
//! A model is matched to its body by
//! [`ModelSource::body`](dc_project::ModelSource::body). Everything the
//! user did stays: each instance keeps its transform, its top and
//! its Z scale, so a tray made 4 mm deeper in the modeller is 4 mm
//! deeper here; a mesh keeps its units, Up, flip and turns; a heightmap
//! keeps its width, its depths, its curve and its smoothing.

use std::sync::Arc;

use dc_geometry::Polyline;
use dc_import::model::{HeightsFile, MeshBody, MeshFile, outline_of_rect, stored_heights};
use dc_project::{
    HeightmapModel, InstanceId, MeshData, Model, ModelId, ModelShape, PictureData, Project,
};

use super::edit::restand;
use super::{
    MeshChoice, Placed, SourceFile, SourceStamp, footprint_mm, heights_of, instances_of,
    mesh_pieces, placed, reseat_model_tabs, stock_top_mm,
};
use crate::error::JobError;

/// Two heights nearer than this are one, mm: half of what a stored
/// length holds ([`dc_project::round_length_mm`]).
const SAME_HEIGHT_MM: f64 = 5e-7;

/// A model's file, read again.
#[derive(Debug, Clone, PartialEq)]
pub enum Reread {
    /// A mesh file's bodies.
    Mesh(MeshFile),
    /// A picture of heights.
    Heights(HeightsFile),
    /// One SVG of a contour heightmap, its filled regions (contour
    /// heightmap addendum, capability 179).
    Contour(dc_import::contour::ReadRegions),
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
    /// For a contour heightmap, how its regions stand against its rows:
    /// matched by key, or what was added and what is gone.
    pub regions: Option<super::contour::RegionsReport>,
}

impl ModelChange {
    /// What changed, in the CLI's words: `Z 12.000 → 16.000 mm ·
    /// outline changed`. The app writes the same from its string table.
    #[must_use]
    pub fn line(&self) -> String {
        let mut parts = Vec::new();
        if self.z_changed() {
            parts.push(format!("Z {:.3} → {:.3} mm", self.z_mm.0, self.z_mm.1));
        }
        if self.outline_changed {
            parts.push("outline changed".to_owned());
        }
        if let Some(regions) = &self.regions {
            parts.push(regions.line());
        }
        if parts.is_empty() {
            parts.push("surface changed".to_owned());
        }
        parts.join(" · ")
    }

    /// Whether the height changed by more than a stored length holds.
    #[must_use]
    pub fn z_changed(&self) -> bool {
        (self.z_mm.1 - self.z_mm.0).abs() > SAME_HEIGHT_MM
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

    /// Whether every contour heightmap it changes still matches its rows
    /// by key (capability 179): only then may following (capability 139)
    /// take it unasked; otherwise it is offered.
    #[must_use]
    pub fn keys_match(&self) -> bool {
        self.changes
            .iter()
            .all(|change| change.regions.as_ref().is_none_or(|r| r.matched))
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
    let from_file = |model: &&Model| super::sources_of(model).iter().any(|s| s.path == path);
    let models: Vec<&Model> = project.models.iter().filter(from_file).collect();
    if models.is_empty() {
        return Err(JobError::NoModelFrom {
            path: path.to_owned(),
        });
    }
    // The kind first, for every model: a file of the other kind changes
    // nothing at all.
    for model in &models {
        let (was, now) = match (&model.shape, file) {
            (ModelShape::Mesh(_), Reread::Heights(_)) => ("mesh", "picture of heights"),
            (ModelShape::Heightmap(_), Reread::Mesh(_)) => ("heightmap", "mesh"),
            (ModelShape::Contour(_), Reread::Mesh(_)) => ("contour heightmap", "mesh"),
            (ModelShape::Contour(_), Reread::Heights(_)) => {
                ("contour heightmap", "picture of heights")
            }
            (ModelShape::Mesh(_), Reread::Contour(_)) => ("mesh", "drawing"),
            (ModelShape::Heightmap(_), Reread::Contour(_)) => ("heightmap", "drawing"),
            _ => continue,
        };
        return Err(JobError::ModelKindChanged {
            path: path.to_owned(),
            name: model.name.clone(),
            was,
            now,
        });
    }
    let mut found = Update {
        path: path.to_owned(),
        stamp,
        changes: Vec::new(),
        same: Vec::new(),
        added: Vec::new(),
        gone: Vec::new(),
    };
    let body_of = |model: &Model| model.source.as_ref().map_or(0, |source| source.body);
    for model in &models {
        let shape = match (&model.shape, file) {
            (ModelShape::Mesh(mesh), Reread::Mesh(file)) => {
                let Some(body) = usize::try_from(body_of(model))
                    .ok()
                    .and_then(|index| file.bodies.get(index))
                else {
                    found.gone.push(model.id.clone());
                    continue;
                };
                let data =
                    MeshData::from_buffers(body.mesh_f32.positions(), body.mesh_f32.triangles());
                (*mesh.data != data).then(|| {
                    let mut mesh = mesh.clone();
                    mesh.data = Arc::new(data);
                    ModelShape::Mesh(mesh)
                })
            }
            (ModelShape::Heightmap(heightmap), Reread::Heights(file)) => {
                if body_of(model) != 0 {
                    found.gone.push(model.id.clone());
                    continue;
                }
                new_heightmap(model, heightmap, file)?.map(ModelShape::Heightmap)
            }
            (ModelShape::Contour(contour), Reread::Contour(read)) => {
                let file = super::sources_of(model)
                    .iter()
                    .position(|s| s.path == path)
                    .and_then(|k| u32::try_from(k).ok())
                    .unwrap_or(0);
                let drawing = super::contour::redrawn(contour, file, read)?;
                let (next, report) = super::contour::rematch(contour, drawing);
                if *next.drawing == *contour.drawing && next.rows == contour.rows {
                    found.same.push(model.id.clone());
                    continue;
                }
                let mut change = change(project, model, ModelShape::Contour(next))?;
                change.regions = Some(report);
                found.changes.push(change);
                continue;
            }
            // Refused above.
            _ => continue,
        };
        match shape {
            Some(shape) => found.changes.push(change(project, model, shape)?),
            None => found.same.push(model.id.clone()),
        }
    }
    if let Reread::Mesh(file) = file {
        for (index, body) in file.bodies.iter().enumerate() {
            // A file holds at most `MAX_BODIES` (64) bodies.
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            if !models.iter().any(|model| body_of(model) == index) {
                found.added.push(AddedBody {
                    index,
                    body: body.clone(),
                });
            }
        }
    }
    Ok(found)
}

/// The heightmap `heightmap` of `model` with the picture of `file`, or
/// `None` when the file holds the picture it has. The width, which end
/// is high, the curve and the smoothing stay; the footprint's height
/// stays for a picture of the same proportions and follows them
/// otherwise.
fn new_heightmap(
    model: &Model,
    heightmap: &HeightmapModel,
    file: &HeightsFile,
) -> Result<Option<HeightmapModel>, JobError> {
    let picture = PictureData::new(stored_heights(&file.picture)?);
    if *heightmap.picture == picture && heightmap.value_range == file.value_range {
        return Ok(None);
    }
    let old = heightmap.picture.header().map_err(|reason| {
        JobError::Model(dc_project::LoadError::Model {
            id: model.id.clone(),
            reason,
        })
    })?;
    let (new_w, new_h) = (file.picture.width_px, file.picture.height_px);
    let same_proportions =
        u64::from(new_w) * u64::from(old.height_px) == u64::from(new_h) * u64::from(old.width_px);
    let height_mm = if same_proportions {
        heightmap.height_mm
    } else {
        let proportions = (f64::from(new_h) / f64::from(new_w))
            / (f64::from(old.height_px) / f64::from(old.width_px));
        let (_, height_mm) = footprint_mm(
            Some(heightmap.width_mm),
            Some(heightmap.height_mm * proportions),
            new_w,
            new_h,
        )?;
        height_mm
    };
    Ok(Some(HeightmapModel {
        height_mm,
        value_range: file.value_range,
        picture: Arc::new(picture),
        ..heightmap.clone()
    }))
}

/// The change that gives `model` the shape `shape`: worked out on a
/// copy of the project, with the rule a mesh stood another way follows
/// ([`restand`]: each instance keeps its transform, its top and its Z
/// scale), so an update and a turn cannot come to differ.
fn change(project: &Project, model: &Model, shape: ModelShape) -> Result<ModelChange, JobError> {
    let id = &model.id;
    let placing = instances_of(project, id);
    let outline_before = project
        .definitions
        .values()
        .find(|definition| definition.model.as_ref() == Some(id))
        .map(|definition| definition.profiles.clone());
    let mut scratch = project.clone();
    let outline = match &shape {
        ModelShape::Mesh(mesh) => {
            let data = Arc::clone(&mesh.data);
            restand(&mut scratch, id, |mesh| mesh.data = data)?;
            scratch
                .definitions
                .values()
                .find(|definition| definition.model.as_ref() == Some(id))
                .map(|definition| definition.profiles.clone())
        }
        ModelShape::Heightmap(heightmap) => Some(vec![outline_of_rect(
            heightmap.width_mm,
            heightmap.height_mm,
        )]),
        ModelShape::Contour(contour) => super::footprint_outline(contour).ok(),
    };
    let natural = |model: &Model| model.natural_height_mm();
    let after = Model {
        shape: shape.clone(),
        ..model.clone()
    };
    let mut instances = Vec::with_capacity(placing.len());
    for instance in &project.instances {
        if !placing.contains(&instance.id) {
            continue;
        }
        let (z_top_mm, z_bottom_before_mm) = heights_of(instance)?;
        let z_bottom_mm = scratch
            .instances
            .iter()
            .find(|i| i.id == instance.id)
            .and_then(|i| i.z_bottom_mm)
            .unwrap_or(z_bottom_before_mm);
        instances.push(InstanceHeights {
            id: instance.id.clone(),
            z_top_mm,
            z_bottom_before_mm,
            z_bottom_mm,
        });
    }
    let z_mm = match instances.first() {
        Some(first) => (
            first.z_top_mm - first.z_bottom_before_mm,
            first.z_top_mm - first.z_bottom_mm,
        ),
        None => (natural(model)?, natural(&after)?),
    };
    // A model nothing places has no outline stored: none to compare.
    let outline = outline.unwrap_or_default();
    Ok(ModelChange {
        id: id.clone(),
        name: model.name.clone(),
        key_before: model.key(),
        outline_changed: outline_before.is_some_and(|before| before != outline),
        shape,
        outline,
        instances,
        z_mm,
        regions: None,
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
    let mut next = project.clone();
    let stale = |name: &str| JobError::ModelChangedSince {
        name: name.to_owned(),
    };
    let ids = update
        .changes
        .iter()
        .map(|change| &change.id)
        .chain(&update.same);
    for id in ids {
        let model = next
            .models
            .iter_mut()
            .find(|m| m.id == *id)
            .ok_or_else(|| JobError::UnknownModel { id: id.clone() })?;
        let name = model.name.clone();
        let Some(source) = super::sources_of_mut(model)
            .into_iter()
            .find(|s| s.path == update.path)
        else {
            return Err(stale(&name));
        };
        source.bytes = update.stamp.bytes;
        source.fnv1a_64 = update.stamp.hex();
    }
    for change in &update.changes {
        let placing = instances_of(project, &change.id);
        let recorded: Vec<&InstanceId> = change.instances.iter().map(|i| &i.id).collect();
        if placing.iter().collect::<Vec<_>>() != recorded {
            return Err(stale(&change.name));
        }
        for model in &mut next.models {
            if model.id == change.id {
                if model.key() != change.key_before {
                    return Err(stale(&change.name));
                }
                model.shape = change.shape.clone();
                // A contour heightmap's further files are in its shape:
                // the one read keeps its new fingerprint.
                for source in super::sources_of_mut(model) {
                    if source.path == update.path {
                        source.bytes = update.stamp.bytes;
                        source.fnv1a_64 = update.stamp.hex();
                    }
                }
            }
        }
        for definition in next.definitions.values_mut() {
            if definition.model.as_ref() == Some(&change.id) {
                definition.profiles.clone_from(&change.outline);
            }
        }
        // A model's tabs keep their places by fraction round the new
        // outline (two-sided functional spec, capability 170).
        reseat_model_tabs(project, &mut next, &change.id, &change.outline);
        for heights in &change.instances {
            let Some(instance) = next.instances.iter_mut().find(|i| i.id == heights.id) else {
                return Err(stale(&change.name));
            };
            // Exactly what the update was worked out from, or not at all.
            let as_recorded = instance.z_top_mm.map(f64::to_bits)
                == Some(heights.z_top_mm.to_bits())
                && instance.z_bottom_mm.map(f64::to_bits)
                    == Some(heights.z_bottom_before_mm.to_bits());
            if !as_recorded {
                return Err(stale(&change.name));
            }
            instance.z_bottom_mm = Some(heights.z_bottom_mm);
        }
    }
    Ok(next)
}

/// The bodies `update` found new, placed for `project` as models
/// (capability 138: *a body that is new is offered as a new model*):
/// each where the file puts it, standing as the file's first model
/// stands (its units, Up and flip), the highest's top at the stock top,
/// and in that model's group when it has one. A body the file does not
/// name is named after the file and its place in it (`pair 3`). A
/// separate step: [`apply_update`] never adds them.
///
/// # Errors
///
/// [`JobError::NoModelFrom`] when no mesh of the project records the
/// update's file, and what [`place_mesh`](super::place_mesh) fails with.
pub fn place_added(project: &Project, update: &Update) -> Result<Placed, JobError> {
    let sibling = project
        .models
        .iter()
        .find_map(|model| match (&model.source, &model.shape) {
            (Some(source), ModelShape::Mesh(mesh)) if source.path == update.path => {
                Some((model, mesh))
            }
            _ => None,
        });
    let Some((sibling, mesh)) = sibling else {
        return Err(JobError::NoModelFrom {
            path: update.path.clone(),
        });
    };
    let stem = file_stem(&update.path);
    let choice = MeshChoice {
        name: stem.to_owned(),
        units: Some(mesh.units),
        up: mesh.up,
        flipped: mesh.flipped,
    };
    let file = MeshFile {
        bodies: update
            .added
            .iter()
            .map(|added| added.body.clone())
            .collect(),
        // The numbers are in the units the file's models already have.
        units: None,
        notes: Vec::new(),
    };
    let source = SourceFile {
        path: update.path.clone(),
        stamp: update.stamp,
    };
    let mut pieces = mesh_pieces(&file, &choice, Some(&source), stock_top_mm(project))?;
    for (piece, added) in pieces.iter_mut().zip(&update.added) {
        if let Some(source) = &mut piece.source {
            source.body = added.index;
        }
        let named = added
            .body
            .name
            .as_ref()
            .is_some_and(|name| !name.trim().is_empty());
        if !named {
            piece.name = format!("{stem} {}", u64::from(added.index) + 1);
        }
    }
    let group = instances_of(project, &sibling.id)
        .first()
        .and_then(|id| project.instances.iter().find(|i| i.id == *id))
        .and_then(|instance| instance.group.clone());
    let mut out = placed(project, stem, pieces);
    // The new bodies join the file's group; they do not make another.
    out.group = None;
    for instance in &mut out.instances {
        instance.group.clone_from(&group);
    }
    Ok(out)
}

/// The name of the file recorded as `path`, without its folders and its
/// extension.
fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}
