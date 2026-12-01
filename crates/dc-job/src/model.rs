// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Models placed in a project (`docs/specs/phase-7/design.md`, "Data
//! model → dc-sim, dc-job, dc-app"; functional spec, capabilities 128 to
//! 132 and 136). The types and the signatures only: every function
//! refuses or answers nothing until the slice's tests, which this commit
//! adds, are made to pass.

#[cfg(test)]
mod tests;

use std::path::Path;

use dc_geometry::TriMesh;
use dc_import::model::{HeightsFile, MeshFile};
use dc_project::{
    FeatureDefinition, FeatureInstance, Group, InstanceId, MeshUnits, Model, ModelId, Project,
    UpAxis,
};

use crate::error::JobError;

/// A file's fingerprint: its length and the 64-bit FNV-1a hash of its
/// bytes.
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
    pub fn of(_bytes: &[u8]) -> Self {
        Self {
            bytes: 0,
            fnv1a_64: 0,
        }
    }

    /// The hash as a project stores it: 16 hex digits.
    #[must_use]
    pub fn hex(self) -> String {
        String::new()
    }
}

/// Where a model's file is and what it held when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// The path a project records.
    pub path: String,
    /// The file's fingerprint.
    pub stamp: SourceStamp,
}

/// The path a project records for a model read from `model_file`.
#[must_use]
pub fn source_path(_project_file: &Path, _model_file: &Path) -> String {
    String::new()
}

/// What the user chooses when a mesh is added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshChoice {
    /// The model's name.
    pub name: String,
    /// What the file's numbers are, for a file that does not say.
    pub units: Option<MeshUnits>,
    /// Which of the file's axes points out of the stock.
    pub up: UpAxis,
    /// Upside down.
    pub flipped: bool,
}

/// What the user chooses when a heightmap is added.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightmapChoice {
    /// The model's name.
    pub name: String,
    /// The footprint's width, mm.
    pub width_mm: f64,
    /// The footprint's height, mm; `None` follows the picture.
    pub height_mm: Option<f64>,
    /// How far below the stock top the brightest pixel is, mm.
    pub white_at_mm: f64,
    /// How far below the stock top the darkest pixel is, mm.
    pub black_at_mm: f64,
    /// The curve.
    pub gamma: f64,
    /// The smoothing's radius, pixels.
    pub smoothing_px: f64,
}

/// What a file becomes in a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// The models.
    pub models: Vec<Model>,
    /// One definition a model.
    pub definitions: Vec<FeatureDefinition>,
    /// One instance a definition.
    pub instances: Vec<FeatureInstance>,
    /// The group, when the file held several bodies.
    pub group: Option<Group>,
}

/// Which of a model's sizes is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeAxis {
    /// Along the model's own X.
    X,
    /// Along the model's own Y.
    Y,
    /// Its height.
    Z,
}

/// Whether a typed size scales the whole model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeLock {
    /// X, Y and Z scale together.
    Locked,
    /// The size is set alone.
    Unlocked,
}

/// One change to a model.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelEdit {
    /// A new name.
    Rename {
        /// The name.
        name: String,
    },
    /// One instance's size along `axis`, mm.
    Size {
        /// The instance.
        instance: InstanceId,
        /// The size typed.
        axis: SizeAxis,
        /// Its new value, mm.
        size_mm: f64,
        /// Whether the other sizes follow.
        lock: SizeLock,
    },
    /// One instance's Top, mm below the stock top.
    Top {
        /// The instance.
        instance: InstanceId,
        /// The depth, mm.
        top_mm: f64,
    },
    /// What a mesh's stored numbers are.
    Units(MeshUnits),
    /// Which of a mesh file's axes is up.
    Up(UpAxis),
    /// Whether a mesh is upside down.
    Flipped(bool),
    /// A mesh's turns about X and about Y, degrees.
    Turn {
        /// About X.
        x_deg: f64,
        /// About Y.
        y_deg: f64,
    },
    /// A heightmap's footprint, mm.
    Footprint {
        /// The width.
        width_mm: Option<f64>,
        /// The height.
        height_mm: Option<f64>,
    },
    /// White at and Black at for one instance of a heightmap, mm.
    Depths {
        /// The instance.
        instance: InstanceId,
        /// The brightest pixel's depth.
        white_at_mm: f64,
        /// The darkest pixel's depth.
        black_at_mm: f64,
    },
    /// Swap a heightmap's White at and Black at.
    Invert,
    /// A heightmap's curve.
    Gamma(f64),
    /// A heightmap's smoothing, pixels.
    Smoothing {
        /// The radius.
        smoothing_px: f64,
    },
}

/// How a model is placed by one of its instances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// The model's size as placed, mm.
    pub size_mm: [f64; 3],
    /// How much the instance scales the model along X, Y and Z.
    pub scale: [f64; 3],
    /// How far the model's highest point is below the stock top, mm.
    pub top_mm: Option<f64>,
    /// How far its lowest point is below the stock top, mm.
    pub bottom_mm: Option<f64>,
}

impl Placement {
    /// Whether the model is scaled as a whole.
    #[must_use]
    pub fn is_even(&self) -> bool {
        false
    }
}

/// Not built yet.
fn not_built<T>() -> Result<T, JobError> {
    Err(JobError::ModelFlat {
        name: "not built".to_owned(),
    })
}

/// The models of the mesh file `file`, placed for `project`.
///
/// # Errors
///
/// Always, until it is built.
pub fn place_mesh(
    _project: &Project,
    _file: &MeshFile,
    _choice: &MeshChoice,
    _source: Option<&SourceFile>,
) -> Result<Placed, JobError> {
    not_built()
}

/// The model of the picture of heights `file`, placed for `project`.
///
/// # Errors
///
/// Always, until it is built.
pub fn place_heightmap(
    _project: &Project,
    _file: &HeightsFile,
    _choice: &HeightmapChoice,
    _source: Option<&SourceFile>,
) -> Result<Placed, JobError> {
    not_built()
}

/// `project` with `placed` appended.
///
/// # Errors
///
/// Always, until it is built.
pub fn add(_project: &Project, _placed: &Placed) -> Result<Project, JobError> {
    not_built()
}

/// `project` with `change` made to its model `id`.
///
/// # Errors
///
/// Always, until it is built.
pub fn edit(_project: &Project, _id: &ModelId, _change: &ModelEdit) -> Result<Project, JobError> {
    not_built()
}

/// `project` with every model's Top kept after a change of thickness.
#[must_use]
pub fn keep_tops(project: &Project, _thickness_before_mm: Option<f64>) -> Project {
    project.clone()
}

/// How the instance `instance` places its model.
///
/// # Errors
///
/// Always, until it is built.
pub fn placement(_project: &Project, _instance: &InstanceId) -> Result<Placement, JobError> {
    not_built()
}

/// A heightmap's White at and Black at as `instance` places it.
///
/// # Errors
///
/// Always, until it is built.
pub fn depths(_project: &Project, _instance: &InstanceId) -> Result<Option<(f64, f64)>, JobError> {
    not_built()
}

/// The mesh of the instance `instance` where the project puts it.
///
/// # Errors
///
/// Always, until it is built.
pub fn world_mesh(_project: &Project, _instance: &InstanceId) -> Result<Option<TriMesh>, JobError> {
    not_built()
}
