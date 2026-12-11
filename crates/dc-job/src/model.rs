// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Models placed in a project (`docs/specs/phase-7/design.md`, "Data
//! model → dc-sim, dc-job, dc-app"; functional spec, capabilities 128 to
//! 132 and 136): what a mesh file or a picture of heights becomes once
//! `dc_import::model` has read it. [`place_mesh`] and [`place_heightmap`]
//! make the models, the definitions that hold their outlines and the
//! instances that place them; [`add`] appends them to a project;
//! [`edit()`] changes one afterwards (its size, its Top, how it stands,
//! what a heightmap's brightness means); [`keep_tops`] is what a change
//! of the stock's thickness does to them; [`update()`] and
//! [`apply_update`] take a file that has changed (capability 138), and
//! [`source_lines`] warns of one that has not been taken (S27).
//! `dreamcarve model` and the app's `Command::AddModels`,
//! `Command::SetModel`, `Command::UpdateModels` and
//! `Command::RelinkModel` are these functions, so both shells write the
//! same project.
//!
//! A model stands in definition space as [`Model::local_mesh`] and
//! [`Model::local_heights`] give it. Its instance's transform places and
//! scales it in plan; the instance's `z_bottom_mm` and `z_top_mm` place
//! and scale it in Z: the model's own heights, from 0 to its natural
//! height, map onto that span. A model's **Top** is how far its highest
//! point is below the stock top, `thickness − z_top_mm`.
//!
//! Nothing here reads a file: the shell reads the bytes, stamps them
//! ([`SourceStamp::of`]) and says where they came from
//! ([`source_path`]).

mod contour;
mod edit;
mod source;
#[cfg(test)]
mod tests;
mod update;
mod view;

use std::path::{Component, Path};
use std::sync::Arc;

use dc_geometry::{Affine3, Digest, MAX_COORDINATE_MM, Polyline, Rect, Transform, TriMesh};
use dc_import::model::{
    HeightsFile, MeshBody, MeshFile, OUTLINE_TOLERANCE_MM, outline, outline_of_rect, stored_heights,
};
use dc_project::{
    DefinitionId, FeatureDefinition, FeatureInstance, Group, GroupId, HeightmapModel, InstanceId,
    MAX_GAMMA, MAX_SMOOTHING_PX, MIN_GAMMA, MeshData, MeshModel, MeshUnits, Model, ModelId,
    ModelShape, ModelSource, PictureData, Project, UpAxis, round_length_mm,
};

use crate::error::JobError;
use crate::import::next_free;

pub use contour::{
    ContourChoice, ContourEdit, ContourFile, PAGE_TOLERANCE_MM, RegionRow, RegionTable, Span,
    change_contour, contour_model, footprint_outline, invert_contour, model_format_refused,
    natural_order, place_contour, place_contour_model, region_table,
};
pub use edit::{ModelEdit, SizeAxis, SizeLock, edit, keep_tops, scale_height};
pub use source::{
    FileStat, Located, NotFollowed, Recorded, SOURCE_CHANGED_CODE, SourceState, classify,
    is_model_name, locate, may_open, plain_name, relink, relinked, source_lines,
};
pub use update::{
    AddedBody, InstanceHeights, ModelChange, Reread, Update, apply_update, place_added, update,
};
pub use view::{
    Standing, TOP_VIEW_MAX_PX, TopView, is_open, standing, top_view, world_heights, world_surface,
};

/// Two scales nearer than this, as a fraction of the larger, are one:
/// what [`Placement::is_even`] calls a model scaled as a whole.
const SAME_SCALE: f64 = 1e-9;

/// A file's fingerprint (design, "Links"): its length and the 64-bit
/// FNV-1a hash of its bytes. It detects change, not tampering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceStamp {
    /// The file's length, bytes.
    pub bytes: u64,
    /// The FNV-1a 64-bit hash of the file's bytes.
    pub fnv1a_64: u64,
}

impl SourceStamp {
    /// The stamp of a file holding `bytes`.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        let mut digest = Digest::new();
        digest.bytes(bytes);
        Self {
            // A slice is never longer than `u64` holds.
            bytes: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            fnv1a_64: digest.finish(),
        }
    }

    /// The hash as a project stores it ([`ModelSource::fnv1a_64`]): 16
    /// hex digits, lower case.
    #[must_use]
    pub fn hex(self) -> String {
        format!("{:016x}", self.fnv1a_64)
    }
}

/// Where a model's file is and what it held when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// The path a project records ([`source_path`]).
    pub path: String,
    /// The file's fingerprint.
    pub stamp: SourceStamp,
}

/// The path a project records for a model read from `model_file`
/// (functional spec, capability 136): relative to the project's folder,
/// with `/` between its parts, when the file is in that folder or below
/// it and every part of the way is a plain name ([`plain_name`]: what
/// [`locate`] will follow); `model_file` as it is given otherwise.
///
/// Pure: nothing is looked up on disk. The caller makes both paths
/// absolute first (the shells do, with the working directory), since a
/// relative path that climbs out of the folder is recorded as given.
#[must_use]
pub fn source_path(project_file: &Path, model_file: &Path) -> String {
    let below = project_file
        .parent()
        .and_then(|folder| model_file.strip_prefix(folder).ok());
    let parts: Option<Vec<String>> = below.and_then(|relative| {
        relative
            .components()
            .map(|part| match part {
                Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect()
    });
    match parts {
        // Only what will be followed again is recorded relative
        // ([`plain_name`]); a name that would be refused is recorded as
        // given, absolute.
        Some(parts) if !parts.is_empty() && parts.iter().all(|part| plain_name(part)) => {
            parts.join("/")
        }
        _ => model_file.to_string_lossy().into_owned(),
    }
}

/// What the user chooses when a mesh is added (functional spec,
/// capability 129).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshChoice {
    /// The model's name: the file's stem unless the user gives another.
    /// A file of several bodies makes a group of this name.
    pub name: String,
    /// What the file's numbers are, for a file that does not say (an STL
    /// or an OBJ). `None` leaves it to the file, and a file that does
    /// not say is then refused: a size is never guessed.
    pub units: Option<MeshUnits>,
    /// Which of the file's axes points out of the stock.
    pub up: UpAxis,
    /// Upside down: a half turn about X after `up`.
    pub flipped: bool,
}

/// What the user chooses when a heightmap is added (functional spec,
/// capability 132).
#[derive(Debug, Clone, PartialEq)]
pub struct HeightmapChoice {
    /// The model's name: the file's stem unless the user gives another.
    pub name: String,
    /// The footprint's width, mm.
    pub width_mm: f64,
    /// The footprint's height, mm; `None` follows the picture's
    /// proportions.
    pub height_mm: Option<f64>,
    /// Top: how far below the stock top the model's highest point is,
    /// mm; negative is above the stock (the maintainer's decision of
    /// 2026-12-09, which replaced White at and Black at).
    pub top_mm: f64,
    /// Depth: the relief's height from its top to its bottom, mm, above
    /// 0.
    pub depth_mm: f64,
    /// Invert: white is the low end. Off, white is the top.
    pub inverted: bool,
    /// The curve: 1 is linear.
    pub gamma: f64,
    /// The smoothing's radius, pixels; 0 is none.
    pub smoothing_px: f64,
}

/// What a file becomes in a project: one model a body, the definition
/// that holds each model's outline, the instance that places each, and
/// the group they are filed in when there are several. The ids are the
/// next free of the project they were placed for.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// The models, in the file's order.
    pub models: Vec<Model>,
    /// One definition a model, its `profiles` the model's outline.
    pub definitions: Vec<FeatureDefinition>,
    /// One instance a definition.
    pub instances: Vec<FeatureInstance>,
    /// The group, named after the file, when the file held several
    /// bodies.
    pub group: Option<Group>,
}

/// One model on its way into a project: everything but the ids.
struct Piece {
    name: String,
    source: Option<ModelSource>,
    shape: ModelShape,
    outline: Vec<Polyline>,
    z_top_mm: f64,
    z_bottom_mm: f64,
}

/// The models of the mesh file `file`, placed for `project` (functional
/// spec, capabilities 128 to 131): one model a body, each where the file
/// puts it, the file's origin at the stock's bottom-left corner, and the
/// highest body's top at the stock top. A body lower in the file is as
/// much lower in the stock. Several bodies are filed in a group named
/// `choice.name`. `source` is recorded on every model, with the body's
/// index.
///
/// # Errors
///
/// [`JobError::ModelUnits`] when neither the file nor `choice` says what
/// the numbers are; [`JobError::ModelOutOfRange`] when the model in millimetres reaches
/// past [`MAX_COORDINATE_MM`]; [`JobError::ModelFlat`] for a body with
/// no height as it stands; and whatever the outline fails with.
pub fn place_mesh(
    project: &Project,
    file: &MeshFile,
    choice: &MeshChoice,
    source: Option<&SourceFile>,
) -> Result<Placed, JobError> {
    let top_mm = stock_top_mm(project);
    let pieces = mesh_pieces(file, choice, source, top_mm)?;
    Ok(placed(project, &choice.name, pieces))
}

/// The model of the picture of heights `file`, placed for `project`
/// (functional spec, capability 132): its footprint's bottom-left corner
/// at the stock's, its highest point `choice.top_mm` below the stock top
/// and its lowest `choice.depth_mm` under that; white is the top unless
/// `choice.inverted`. The picture is stored
/// as a 16-bit grayscale PNG whatever the file was.
///
/// # Errors
///
/// [`JobError::ModelSetting`] for a width, a height, a depth, a curve or
/// a smoothing that cannot be used, and for a Depth that is not above 0;
/// [`JobError::ModelOutOfRange`] for a footprint past
/// [`MAX_COORDINATE_MM`]; [`JobError::Picture`] when the picture cannot
/// be encoded.
pub fn place_heightmap(
    project: &Project,
    file: &HeightsFile,
    choice: &HeightmapChoice,
    source: Option<&SourceFile>,
) -> Result<Placed, JobError> {
    let top_mm = stock_top_mm(project);
    let piece = heightmap_piece(file, choice, source, top_mm)?;
    Ok(placed(project, &choice.name, vec![piece]))
}

/// `project` with `placed` appended: its models after the project's, its
/// definitions, its instances at the end of the Design Tree, and its
/// group.
///
/// # Errors
///
/// [`JobError::ModelIdTaken`] when the project already uses one of
/// `placed`'s ids: it was placed for another project, or the project
/// has changed since.
pub fn add(project: &Project, placed: &Placed) -> Result<Project, JobError> {
    let taken = |id: &str| JobError::ModelIdTaken { id: id.to_owned() };
    let mut next = project.clone();
    for model in &placed.models {
        if next.models.iter().any(|m| m.id == model.id) {
            return Err(taken(model.id.as_str()));
        }
        next.models.push(model.clone());
    }
    for definition in &placed.definitions {
        if next.definitions.contains_key(&definition.id) {
            return Err(taken(definition.id.as_str()));
        }
        next.definitions
            .insert(definition.id.clone(), definition.clone());
    }
    for instance in &placed.instances {
        if next.instances.iter().any(|i| i.id == instance.id) {
            return Err(taken(instance.id.as_str()));
        }
        next.instances.push(instance.clone());
    }
    if let Some(group) = &placed.group {
        if next.groups.iter().any(|g| g.id == group.id) {
            return Err(taken(group.id.as_str()));
        }
        next.groups.push(group.clone());
    }
    Ok(next)
}

/// The height of the stock's top above its bottom, where a new model's
/// top goes and what its Top is measured from: the thickness, or 0, the
/// stock's bottom, while it has none (the maintainer's report on phase
/// 7: a model is added before the thickness is set, as a drawing is).
/// [`keep_tops`] lifts every model with the top when the thickness is
/// set, so a model keeps its Top whichever comes first.
pub(crate) fn stock_top_mm(project: &Project) -> f64 {
    project.stock.thickness_mm.unwrap_or(0.0)
}

/// What the numbers of `file` are: the file's own word, else the
/// user's.
fn mesh_units(file: &MeshFile, choice: &MeshChoice) -> Result<MeshUnits, JobError> {
    file.units.or(choice.units).ok_or(JobError::ModelUnits)
}

/// The least and greatest height, mm, of `body` once it stands as
/// `choice` says: the file's Z, Y or X by `up`, turned over by the flip,
/// in millimetres. What [`Model::local_mesh`] has before it rests the
/// model at 0, which is how the bodies of one file keep their heights
/// relative to each other.
fn stood_range_mm(body: &MeshBody, units: MeshUnits, choice: &MeshChoice) -> (f64, f64) {
    let factor = units.mm_per_unit();
    let sign = if choice.flipped { -1.0 } else { 1.0 };
    let mut range = (f64::INFINITY, f64::NEG_INFINITY);
    for &[x, y, z] in body.mesh_f32.positions() {
        let up = match choice.up {
            UpAxis::Z => z,
            UpAxis::Y => y,
            UpAxis::X => x,
        };
        let height_mm = f64::from(up) * factor * sign;
        range = (range.0.min(height_mm), range.1.max(height_mm));
    }
    range
}

/// How far the bodies of `file` reach in height together, mm, as
/// `choice` stands them: what a project started from the file takes for
/// its stock's thickness.
pub(crate) fn mesh_extent_mm(file: &MeshFile, choice: &MeshChoice) -> Result<f64, JobError> {
    let units = mesh_units(file, choice)?;
    let (low, high) = file
        .bodies
        .iter()
        .map(|body| stood_range_mm(body, units, choice))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |all, one| {
            (all.0.min(one.0), all.1.max(one.1))
        });
    let extent_mm = high - low;
    if extent_mm.is_finite() && extent_mm <= MAX_COORDINATE_MM {
        Ok(extent_mm)
    } else {
        Err(JobError::ModelOutOfRange {
            name: choice.name.clone(),
            limit_mm: MAX_COORDINATE_MM,
        })
    }
}

/// The bodies of `file` as pieces, the highest's top at `top_mm`.
fn mesh_pieces(
    file: &MeshFile,
    choice: &MeshChoice,
    source: Option<&SourceFile>,
    top_mm: f64,
) -> Result<Vec<Piece>, JobError> {
    let units = mesh_units(file, choice)?;
    let ranges: Vec<(f64, f64)> = file
        .bodies
        .iter()
        .map(|body| stood_range_mm(body, units, choice))
        .collect();
    let highest_mm = ranges
        .iter()
        .map(|range| range.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let several = file.bodies.len() > 1;
    let mut pieces = Vec::with_capacity(file.bodies.len());
    for (index, (body, range)) in file.bodies.iter().zip(&ranges).enumerate() {
        let name = match (&body.name, several) {
            (Some(name), _) if !name.trim().is_empty() => name.clone(),
            (_, true) => format!("{} {}", choice.name, index + 1),
            (_, false) => choice.name.clone(),
        };
        let shape = ModelShape::Mesh(MeshModel {
            units,
            up: choice.up,
            flipped: choice.flipped,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(
                body.mesh_f32.positions(),
                body.mesh_f32.triangles(),
            )),
        });
        let (local, outline) = stood(&name, &shape)?;
        let z_top_mm = round_length_mm(top_mm - (highest_mm - range.1));
        let z_bottom_mm = round_length_mm(z_top_mm - local.bounds().height_mm());
        check_heights(&name, z_top_mm, z_bottom_mm)?;
        pieces.push(Piece {
            source: source.map(|file| model_source(file, index)),
            name,
            shape,
            outline,
            z_top_mm,
            z_bottom_mm,
        });
    }
    Ok(pieces)
}

/// A mesh model's shape as it stands in definition space, checked, with
/// its outline: what placing, turning and updating each need. `name` is
/// for the refusal.
fn stood(name: &str, shape: &ModelShape) -> Result<(TriMesh, Vec<Polyline>), JobError> {
    // The pieces have no ids yet, so a mesh that cannot be read is
    // named by its name.
    let probe = Model {
        id: ModelId::new(name),
        name: name.to_owned(),
        source: None,
        shape: shape.clone(),
        seen_from: dc_project::Face::Top,
    };
    let local = probe.local_mesh()?.ok_or_else(|| JobError::ModelKind {
        name: name.to_owned(),
        wanted: "mesh",
    })?;
    let bounds = local.bounds();
    let within = |v: f64| v.is_finite() && v.abs() <= MAX_COORDINATE_MM;
    if ![
        bounds.min.x,
        bounds.min.y,
        bounds.max.x,
        bounds.max.y,
        bounds.max.z,
    ]
    .into_iter()
    .all(within)
    {
        return Err(JobError::ModelOutOfRange {
            name: name.to_owned(),
            limit_mm: MAX_COORDINATE_MM,
        });
    }
    if round_length_mm(bounds.height_mm()) <= 0.0 {
        return Err(JobError::ModelFlat {
            name: name.to_owned(),
        });
    }
    let outline = outline(&local, OUTLINE_TOLERANCE_MM)?;
    Ok((local, outline))
}

/// The heights of an instance of a model can be stored: both within the
/// coordinate limit, the top above the bottom.
fn check_heights(name: &str, z_top_mm: f64, z_bottom_mm: f64) -> Result<(), JobError> {
    let within = |v: f64| v.is_finite() && v.abs() <= MAX_COORDINATE_MM;
    if !(within(z_top_mm) && within(z_bottom_mm)) {
        return Err(JobError::ModelOutOfRange {
            name: name.to_owned(),
            limit_mm: MAX_COORDINATE_MM,
        });
    }
    if z_top_mm <= z_bottom_mm {
        return Err(JobError::ModelFlat {
            name: name.to_owned(),
        });
    }
    Ok(())
}

/// A setting of a model that cannot be used.
fn setting(field: &'static str, value: f64, expected: &'static str) -> JobError {
    JobError::ModelSetting {
        field,
        value,
        expected,
    }
}

/// A heightmap's curve can be stored.
fn check_gamma(gamma: f64) -> Result<(), JobError> {
    if gamma.is_finite() && (MIN_GAMMA..=MAX_GAMMA).contains(&gamma) {
        Ok(())
    } else {
        Err(setting("gamma", gamma, "from 0.1 to 10"))
    }
}

/// A heightmap's smoothing can be stored.
fn check_smoothing(smoothing_px: f64) -> Result<(), JobError> {
    if smoothing_px.is_finite() && (0.0..=MAX_SMOOTHING_PX).contains(&smoothing_px) {
        Ok(())
    } else {
        Err(setting("smoothing_px", smoothing_px, "from 0 to 50 pixels"))
    }
}

/// A heightmap's footprint, `(width_mm, height_mm)`, from what was asked
/// of a `width_px × height_px` picture: a side that is not given follows
/// the pixels' proportions, rounded as every stored length is.
fn footprint_mm(
    width_mm: Option<f64>,
    height_mm: Option<f64>,
    width_px: u32,
    height_px: u32,
) -> Result<(f64, f64), JobError> {
    let (w_px, h_px) = (f64::from(width_px), f64::from(height_px));
    let (width_mm, height_mm) = match (width_mm, height_mm) {
        (Some(width_mm), Some(height_mm)) => (width_mm, height_mm),
        (Some(width_mm), None) => (width_mm, width_mm * h_px / w_px),
        (None, Some(height_mm)) => (height_mm * w_px / h_px, height_mm),
        (None, None) => return Err(setting("width_mm", f64::NAN, "a width or a height")),
    };
    let (width_mm, height_mm) = (round_length_mm(width_mm), round_length_mm(height_mm));
    let usable = |v: f64| v.is_finite() && v > 0.0 && v <= MAX_COORDINATE_MM;
    if !usable(width_mm) {
        return Err(setting("width_mm", width_mm, "a length above 0"));
    }
    if !usable(height_mm) {
        return Err(setting("height_mm", height_mm, "a length above 0"));
    }
    Ok((width_mm, height_mm))
}

/// The heights above the stock's bottom of a heightmap whose highest
/// point is `top_mm` below `stock_top_mm` and whose relief is
/// `depth_mm` deep: its top, then its bottom.
fn heightmap_heights(
    stock_top_mm: f64,
    top_mm: f64,
    depth_mm: f64,
) -> Result<(f64, f64), JobError> {
    if !top_mm.is_finite() {
        return Err(setting("top_mm", top_mm, "a depth in mm"));
    }
    let z_top_mm = round_length_mm(stock_top_mm - top_mm);
    let z_bottom_mm = bottom_under(z_top_mm, depth_mm)?;
    Ok((z_top_mm, z_bottom_mm))
}

/// The bottom of a relief `depth_mm` deep under its top `z_top_mm`,
/// rounded as every stored length is.
///
/// # Errors
///
/// [`JobError::ModelSetting`] for a Depth that is not above 0, or that
/// rounds to none.
pub(crate) fn bottom_under(z_top_mm: f64, depth_mm: f64) -> Result<f64, JobError> {
    let z_bottom_mm = round_length_mm(z_top_mm - depth_mm);
    if !(depth_mm.is_finite() && depth_mm > 0.0 && z_bottom_mm < z_top_mm) {
        return Err(setting(
            "depth_mm",
            depth_mm,
            "a length above 0: a heightmap needs some height",
        ));
    }
    Ok(z_bottom_mm)
}

/// What a heightmap of `width_px × height_px` pixels would be on a
/// stock whose top is `top_mm` above its bottom, as `choice` asks:
/// its footprint, `(width_mm, height_mm)`. Everything
/// [`place_heightmap`] checks of the choice, without storing the
/// picture: what a sheet asks while the user types.
///
/// # Errors
///
/// [`JobError::ModelSetting`] for a width, a height, a depth, a curve or
/// a smoothing that cannot be used, and for a Depth that is not above 0;
/// [`JobError::ModelOutOfRange`] and [`JobError::ModelFlat`] for heights
/// that cannot be stored.
pub fn check_heightmap(
    width_px: u32,
    height_px: u32,
    choice: &HeightmapChoice,
    top_mm: f64,
) -> Result<(f64, f64), JobError> {
    let footprint = footprint_mm(Some(choice.width_mm), choice.height_mm, width_px, height_px)?;
    check_gamma(choice.gamma)?;
    check_smoothing(choice.smoothing_px)?;
    let (z_top_mm, z_bottom_mm) = heightmap_heights(top_mm, choice.top_mm, choice.depth_mm)?;
    check_heights(&choice.name, z_top_mm, z_bottom_mm)?;
    Ok(footprint)
}

/// The picture `file` as a piece, the stock top at `top_mm`.
fn heightmap_piece(
    file: &HeightsFile,
    choice: &HeightmapChoice,
    source: Option<&SourceFile>,
    top_mm: f64,
) -> Result<Piece, JobError> {
    let picture = &file.picture;
    let (width_mm, height_mm) = footprint_mm(
        Some(choice.width_mm),
        choice.height_mm,
        picture.width_px,
        picture.height_px,
    )?;
    check_gamma(choice.gamma)?;
    check_smoothing(choice.smoothing_px)?;
    let (z_top_mm, z_bottom_mm) = heightmap_heights(top_mm, choice.top_mm, choice.depth_mm)?;
    check_heights(&choice.name, z_top_mm, z_bottom_mm)?;
    let white_is_high = !choice.inverted;
    Ok(Piece {
        name: choice.name.clone(),
        source: source.map(|file| model_source(file, 0)),
        shape: ModelShape::Heightmap(HeightmapModel {
            width_mm,
            height_mm,
            white_is_high,
            gamma: choice.gamma,
            smoothing_px: choice.smoothing_px,
            value_range: file.value_range,
            picture: Arc::new(PictureData::new(stored_heights(picture)?)),
        }),
        outline: vec![outline_of_rect(width_mm, height_mm)],
        z_top_mm,
        z_bottom_mm,
    })
}

/// What a model records of `file`, for the body `index` of it.
fn model_source(file: &SourceFile, index: usize) -> ModelSource {
    ModelSource {
        path: file.path.clone(),
        bytes: file.stamp.bytes,
        fnv1a_64: file.stamp.hex(),
        // A file holds at most `MAX_BODIES` (64) bodies.
        body: u32::try_from(index).unwrap_or(u32::MAX),
        follow: false,
    }
}

/// `pieces` under the next free ids of `project`, each placed by an
/// identity transform (the file's origin is the stock's bottom-left
/// corner, as a drawing's is), in a group named `group_name` when there
/// are several.
fn placed(project: &Project, group_name: &str, pieces: Vec<Piece>) -> Placed {
    let first_model = next_free(project.models.iter().map(|m| m.id.as_str()), 'm');
    let first_definition = next_free(project.definitions.keys().map(DefinitionId::as_str), 'd');
    let first_instance = next_free(project.instances.iter().map(|i| i.id.as_str()), 'i');
    let group = (pieces.len() > 1).then(|| Group {
        id: GroupId::new(format!(
            "g{}",
            next_free(project.groups.iter().map(|g| g.id.as_str()), 'g')
        )),
        name: group_name.to_owned(),
        together: true,
    });
    let mut out = Placed {
        models: Vec::with_capacity(pieces.len()),
        definitions: Vec::with_capacity(pieces.len()),
        instances: Vec::with_capacity(pieces.len()),
        group,
    };
    let ids = (first_model..)
        .zip(first_definition..)
        .zip(first_instance..);
    for (((m, d), i), piece) in ids.zip(pieces) {
        let model = ModelId::new(format!("m{m}"));
        let definition = DefinitionId::new(format!("d{d}"));
        out.models.push(Model {
            id: model.clone(),
            name: piece.name.clone(),
            source: piece.source,
            shape: piece.shape,
            seen_from: dc_project::Face::Top,
        });
        out.definitions.push(FeatureDefinition {
            id: definition.clone(),
            name: piece.name.clone(),
            shape: None,
            profiles: piece.outline,
            model: Some(model),
        });
        out.instances.push(FeatureInstance {
            id: InstanceId::new(format!("i{i}")),
            definition,
            transform: Transform::IDENTITY,
            name: piece.name,
            visible: true,
            locked: false,
            construction: false,
            group: out.group.as_ref().map(|group| group.id.clone()),
            z_top_mm: Some(piece.z_top_mm),
            z_bottom_mm: Some(piece.z_bottom_mm),
        });
    }
    out
}

/// The model `id` of `project`.
fn find<'a>(project: &'a Project, id: &ModelId) -> Result<&'a Model, JobError> {
    project
        .models
        .iter()
        .find(|m| m.id == *id)
        .ok_or_else(|| JobError::UnknownModel { id: id.clone() })
}

/// The instances that place the model `id`, in the project's order.
#[must_use]
pub fn instances_of(project: &Project, id: &ModelId) -> Vec<InstanceId> {
    project
        .instances
        .iter()
        .filter(|instance| {
            project
                .definitions
                .get(&instance.definition)
                .is_some_and(|definition| definition.model.as_ref() == Some(id))
        })
        .map(|instance| instance.id.clone())
        .collect()
}

/// The instance `id` of `project` and the model it places.
fn placed_model<'a>(
    project: &'a Project,
    id: &InstanceId,
) -> Result<(&'a FeatureInstance, &'a Model), JobError> {
    let not_a_model = || JobError::NotAModel { id: id.clone() };
    let instance = project
        .instances
        .iter()
        .find(|i| i.id == *id)
        .ok_or_else(not_a_model)?;
    let model = project
        .definitions
        .get(&instance.definition)
        .and_then(|definition| definition.model.as_ref())
        .and_then(|model| project.models.iter().find(|m| m.id == *model))
        .ok_or_else(not_a_model)?;
    Ok((instance, model))
}

/// A model's own box in definition space: what [`placement_with`] needs
/// of the model, and all it needs. Reading it from a mesh reads every
/// vertex ([`local_box`]), so what asks often keeps it by
/// [`Model::key`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalBox {
    /// The model's extent in plan, mm.
    pub plan: Rect,
    /// Its own height, mm: 1 for a heightmap, whose heights are
    /// fractions.
    pub natural_height_mm: f64,
}

/// The box of `model` in definition space.
///
/// # Errors
///
/// [`JobError::Model`] when the model cannot be read.
pub fn local_box(model: &Model) -> Result<LocalBox, JobError> {
    let (plan, natural_height_mm) = box_of(model)?;
    Ok(LocalBox {
        plan,
        natural_height_mm,
    })
}

/// A model's own box in definition space: its extent in plan, and its
/// natural height (1 for a heightmap).
fn box_of(model: &Model) -> Result<(Rect, f64), JobError> {
    match &model.shape {
        ModelShape::Mesh(_) => {
            let bounds = model
                .local_mesh()?
                .ok_or_else(|| JobError::ModelKind {
                    name: model.name.clone(),
                    wanted: "mesh",
                })?
                .bounds();
            Ok((bounds.plan(), bounds.height_mm()))
        }
        ModelShape::Heightmap(heightmap) => Ok((
            Rect {
                min: dc_geometry::Point::new(0.0, 0.0),
                max: dc_geometry::Point::new(heightmap.width_mm, heightmap.height_mm),
            },
            1.0,
        )),
        // Its page: a band may reach past it, as its outline shows.
        ModelShape::Contour(contour) => Ok((
            Rect {
                min: dc_geometry::Point::new(0.0, 0.0),
                max: dc_geometry::Point::new(contour.width_mm, contour.height_mm),
            },
            1.0,
        )),
    }
}

/// How much `transform` scales along the definition's X and along its Y.
fn plan_scales(transform: Transform) -> (f64, f64) {
    let [a, b, c, d, _, _] = transform.coeffs();
    (a.hypot(b), c.hypot(d))
}

/// The two heights of an instance of a model, `(z_top_mm, z_bottom_mm)`.
fn heights_of(instance: &FeatureInstance) -> Result<(f64, f64), JobError> {
    match (instance.z_top_mm, instance.z_bottom_mm) {
        (Some(top), Some(bottom)) => Ok((top, bottom)),
        _ => Err(JobError::ModelWithoutHeights {
            id: instance.id.clone(),
        }),
    }
}

/// How a model is placed by one of its instances (functional spec,
/// capability 131): what its Properties read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The model's size as placed, mm: its own extent along its X, its Y
    /// and its Z, each times the instance's scale along it. A model
    /// rotated in plan keeps its sizes.
    pub size_mm: [f64; 3],
    /// How much the instance scales the model along its X, Y and Z. A
    /// heightmap's Z scale is its height in mm, its own being 1.
    pub scale: [f64; 3],
    /// How far the model's highest point is below the stock top, mm,
    /// the top at the stock's bottom while it has no thickness
    /// (0). Always set; an `Option` for its readers.
    pub top_mm: Option<f64>,
    /// How far its lowest point is below the stock top, mm.
    pub bottom_mm: Option<f64>,
}

impl Placement {
    /// Whether the model is scaled as a whole: its plan scale and its Z
    /// scale agree, which is when the Inspector's lock starts on.
    #[must_use]
    pub fn is_even(&self) -> bool {
        let [x, y, z] = self.scale;
        let largest = x.max(y).max(z);
        let near = |a: f64, b: f64| (a - b).abs() <= SAME_SCALE * largest;
        near(x, y) && near(x, z)
    }
}

/// How the instance `instance` places its model.
///
/// # Errors
///
/// [`JobError::NotAModel`] when `instance` is not an instance of a
/// model, [`JobError::ModelWithoutHeights`] when it lacks a height, and
/// [`JobError::Model`] when the model cannot be read.
pub fn placement(project: &Project, instance: &InstanceId) -> Result<Placement, JobError> {
    let (_, model) = placed_model(project, instance)?;
    placement_with(project, instance, local_box(model)?)
}

/// [`placement`] of an instance whose model's box is `local`, already
/// read ([`local_box`]): nothing of the model's geometry is read again.
///
/// # Errors
///
/// [`JobError::NotAModel`] when `instance` is not an instance of a
/// model, and [`JobError::ModelWithoutHeights`] when it lacks a height.
pub fn placement_with(
    project: &Project,
    instance: &InstanceId,
    local: LocalBox,
) -> Result<Placement, JobError> {
    let (instance, _) = placed_model(project, instance)?;
    let (plan, natural_mm) = (local.plan, local.natural_height_mm);
    let (scale_x, scale_y) = plan_scales(instance.transform);
    let (top, bottom) = heights_of(instance)?;
    let span_mm = top - bottom;
    Ok(Placement {
        size_mm: [
            plan.width_mm() * scale_x,
            plan.height_mm() * scale_y,
            span_mm,
        ],
        scale: [scale_x, scale_y, span_mm / natural_mm],
        top_mm: Some(stock_top_mm(project) - top),
        bottom_mm: Some(stock_top_mm(project) - bottom),
    })
}

/// A heightmap's Depth as its instance `instance` places it: the
/// relief's height from its top to its bottom, mm. `None` for a mesh,
/// whose height is its Size Z.
///
/// # Errors
///
/// As [`placement`].
pub fn depth(project: &Project, instance: &InstanceId) -> Result<Option<f64>, JobError> {
    let (instance, model) = placed_model(project, instance)?;
    if !matches!(
        model.shape,
        ModelShape::Heightmap(_) | ModelShape::Contour(_)
    ) {
        return Ok(None);
    }
    let (top, bottom) = heights_of(instance)?;
    Ok(Some(top - bottom))
}

/// The mesh of the instance `instance` where the project puts it:
/// millimetres, the stock's bottom-left corner at the origin and its
/// bottom at Z 0. `None` for a heightmap. A mirrored instance is the
/// mirror image, its faces still counter-clockwise from outside
/// ([`TriMesh::map`]); functional spec, acceptance 164.
///
/// # Errors
///
/// As [`placement`], and [`JobError::ModelOutOfRange`] when the placed
/// mesh leaves the range of finite numbers.
pub fn world_mesh(project: &Project, instance: &InstanceId) -> Result<Option<TriMesh>, JobError> {
    let (instance, model) = placed_model(project, instance)?;
    let Some(local) = model.local_mesh()? else {
        return Ok(None);
    };
    let (top, bottom) = heights_of(instance)?;
    let natural_mm = local.bounds().height_mm();
    let z_scale = if natural_mm > 0.0 {
        (top - bottom) / natural_mm
    } else {
        1.0
    };
    let place = Affine3::scale(1.0, 1.0, z_scale)
        .then(Affine3::translate(0.0, 0.0, bottom))
        .then(Affine3::from_plan(instance.transform));
    local
        .map(&place)
        .map(Some)
        .map_err(|_| JobError::ModelOutOfRange {
            name: model.name.clone(),
            limit_mm: MAX_COORDINATE_MM,
        })
}

/// One model of a project, for `dreamcarve model list`.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelRow {
    /// The model's id.
    pub id: ModelId,
    /// Its name.
    pub name: String,
    /// `mesh` or `heightmap`.
    pub kind: &'static str,
    /// Its size, mm, along X, Y and Z: as its first instance places it,
    /// or its own when nothing places it.
    pub size_mm: [f64; 3],
    /// How far its highest point is below the stock top as its first
    /// instance places it, mm; `None` when nothing places it or the
    /// stock has no thickness.
    pub top_mm: Option<f64>,
    /// The file it came from, as the project records it.
    pub source: Option<String>,
    /// The instances that place it.
    pub instances: Vec<InstanceId>,
}

/// Every file `model` is made from, in order: its source, then a contour
/// heightmap's further files (one file a region; contour heightmap
/// addendum, capability 173).
#[must_use]
pub fn sources_of(model: &Model) -> Vec<&ModelSource> {
    let mut out: Vec<&ModelSource> = model.source.iter().collect();
    if let ModelShape::Contour(contour) = &model.shape {
        out.extend(&contour.more_sources);
    }
    out
}

/// [`sources_of`], to change.
pub fn sources_of_mut(model: &mut Model) -> Vec<&mut ModelSource> {
    let mut out: Vec<&mut ModelSource> = model.source.iter_mut().collect();
    if let ModelShape::Contour(contour) = &mut model.shape {
        out.extend(contour.more_sources.iter_mut());
    }
    out
}

/// The models of `project`, in its order.
///
/// # Errors
///
/// [`JobError::Model`] for a model that cannot be read.
pub fn model_rows(project: &Project) -> Result<Vec<ModelRow>, JobError> {
    project
        .models
        .iter()
        .map(|model| {
            let instances = instances_of(project, &model.id);
            let placed = instances
                .first()
                .and_then(|instance| placement(project, instance).ok());
            let size_mm = match placed {
                Some(placed) => placed.size_mm,
                None => {
                    let (plan, natural_mm) = box_of(model)?;
                    [plan.width_mm(), plan.height_mm(), natural_mm]
                }
            };
            Ok(ModelRow {
                id: model.id.clone(),
                name: model.name.clone(),
                kind: match model.shape {
                    ModelShape::Mesh(_) => "mesh",
                    ModelShape::Heightmap(_) => "heightmap",
                    ModelShape::Contour(_) => "contour heightmap",
                },
                size_mm,
                top_mm: placed.and_then(|placed| placed.top_mm),
                source: model.source.as_ref().map(|source| source.path.clone()),
                instances,
            })
        })
        .collect()
}

/// The model of `project` named `name`: by its id (`m1`), else by its
/// name when one model has it.
///
/// # Errors
///
/// [`JobError::NoModelNamed`] when none has it and
/// [`JobError::ModelNameShared`] when several do.
pub fn find_named<'a>(project: &'a Project, name: &str) -> Result<&'a Model, JobError> {
    if let Some(model) = project.models.iter().find(|m| m.id.as_str() == name) {
        return Ok(model);
    }
    let mut named = project.models.iter().filter(|m| m.name == name);
    match (named.next(), named.next()) {
        (Some(model), None) => Ok(model),
        (None, _) => Err(JobError::NoModelNamed {
            name: name.to_owned(),
        }),
        (Some(first), Some(second)) => Err(JobError::ModelNameShared {
            name: name.to_owned(),
            ids: [first, second]
                .into_iter()
                .chain(named)
                .map(|m| m.id.as_str().to_owned())
                .collect(),
        }),
    }
}

/// Where a model tab goes when its model's outline changes from `old`
/// to `new` (two-sided functional spec, capability 170;
/// `docs/specs/phase-7/two-sided-design.md`, "Linked models and
/// copies"), both lists of profiles in definition space, mm: the tab at
/// `at` on profile `profile` of `old`. Its fraction round the outline,
/// `f = along / length` measured from the old profile's first vertex
/// `v`, is laid off on the new profile from an anchor: the new
/// profile's point nearest `v` mapped from the old outline's box onto
/// the new one's, since a new outline's first vertex is wherever the
/// outline code starts. Both outlines are counter-clockwise, so the
/// fraction runs the same way round. A profile the new outline has not
/// is its first, the largest. The new profile's index and the point.
///
/// `None` when it cannot be worked out: the old profile is not there or
/// has no length, or the new outline has no profile with a length. The
/// tab is then left where it was, for validation to report
/// (`model_tab_not_on_model`) and the surface to refuse, never dropped
/// and never moved by a guess.
#[must_use]
pub fn reseat_model_tab(
    old: &[Polyline],
    profile: usize,
    at: dc_geometry::Point,
    new: &[Polyline],
) -> Option<(usize, dc_geometry::Point)> {
    let before = old.get(profile)?;
    let before_mm = before.length_mm();
    let index = if profile < new.len() { profile } else { 0 };
    let after = new.get(index)?;
    let after_mm = after.length_mm();
    if !(before_mm > dc_geometry::EPS_MM && after_mm > dc_geometry::EPS_MM) {
        return None;
    }
    let fraction = dc_geometry::nearest_point(before, at)?.along_mm / before_mm;
    let first = before.vertices().first()?;
    let v = dc_geometry::Point::new(first.x, first.y);
    let (old_box, new_box) = (outline_box(old)?, outline_box(new)?);
    let across = |p: f64, from: (f64, f64), to: (f64, f64)| {
        let (span, onto) = (from.1 - from.0, to.1 - to.0);
        if span > dc_geometry::EPS_MM {
            to.0 + (p - from.0) / span * onto
        } else {
            f64::midpoint(to.0, to.1)
        }
    };
    let mapped = dc_geometry::Point::new(
        across(
            v.x,
            (old_box.min.x, old_box.max.x),
            (new_box.min.x, new_box.max.x),
        ),
        across(
            v.y,
            (old_box.min.y, old_box.max.y),
            (new_box.min.y, new_box.max.y),
        ),
    );
    let anchor_mm = dc_geometry::nearest_point(after, mapped)?.along_mm;
    let along_mm = (anchor_mm + fraction * after_mm).rem_euclid(after_mm);
    let (point, _) = after.point_at(along_mm)?;
    Some((index, point))
}

/// The box round every profile of an outline, mm; `None` for none.
fn outline_box(profiles: &[Polyline]) -> Option<Rect> {
    profiles
        .iter()
        .filter_map(Polyline::bounds)
        .reduce(|all, b| all.including(b.min).including(b.max))
}

/// `next`'s model tabs on instances of model `id` re-seated on its new
/// outline `outline` ([`reseat_model_tab`]), from where they were on
/// the outline `before` held. A tab whose place cannot be worked out is
/// left as it was.
fn reseat_model_tabs(before: &Project, next: &mut Project, id: &ModelId, outline: &[Polyline]) {
    for tab in &mut next.model_tabs {
        let Some(definition) = before
            .instances
            .iter()
            .find(|i| i.id == tab.instance)
            .and_then(|instance| before.definitions.get(&instance.definition))
            .filter(|definition| definition.model.as_ref() == Some(id))
        else {
            continue;
        };
        if definition.profiles == outline {
            continue;
        }
        let at = dc_geometry::Point::new(tab.x_mm, tab.y_mm);
        if let Some((profile, point)) =
            reseat_model_tab(&definition.profiles, tab.profile, at, outline)
        {
            tab.profile = profile;
            tab.x_mm = point.x;
            tab.y_mm = point.y;
        }
    }
}
