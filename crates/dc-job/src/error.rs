// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The crate's error type: what a job step cannot do with the project or
//! drawing it was given. Generation and emission report their problems as
//! [`crate::Findings`], not as this error, so that every problem of a
//! project is reported at once.

use dc_cam::CamError;
use dc_project::{InstanceId, ModelId, OperationId};

/// Why a job step could not produce its result.
#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// A drawing with no shapes makes no project
    /// ([`crate::project_from::drawing`]).
    #[error("the drawing contains no shapes to import")]
    NoShapes,
    /// The drawing plus the stock margin is larger than
    /// [`dc_geometry::MAX_COORDINATE_MM`], which validation would reject
    /// ([`crate::project_from::drawing`]).
    #[error(
        "with a {margin_mm} mm margin the drawing needs a {width_mm:.2} × {height_mm:.2} mm stock, \
         larger than the {limit_mm} mm limit; make the drawing smaller"
    )]
    StockTooLarge {
        /// The stock width the drawing would need, mm.
        width_mm: f64,
        /// The stock height the drawing would need, mm.
        height_mm: f64,
        /// The margin added on each side, mm.
        margin_mm: f64,
        /// The coordinate limit, mm.
        limit_mm: f64,
    },
    /// A picture's width or height is not a positive, finite length
    /// ([`crate::picture::PictureSize`]).
    #[error("a picture's width or height must be a positive length in mm, not {size_mm}")]
    PictureSize {
        /// The size asked for, mm.
        size_mm: f64,
    },
    /// The simulated stock could not be written as a picture
    /// ([`crate::simulate::heightmap_png`]).
    #[error("the heightmap could not be encoded: {reason}")]
    Heightmap {
        /// What the encoder said.
        reason: String,
    },
    /// A picture's footprint would reach further from the origin than
    /// [`dc_geometry::MAX_COORDINATE_MM`] ([`crate::picture::picture_into`]).
    #[error(
        "the picture's footprint, {width_mm:.3} × {height_mm:.3} mm at ({x_mm:.3}, {y_mm:.3}), \
         reaches beyond {limit_mm} mm from the origin"
    )]
    PictureOutOfRange {
        /// X of the footprint's bottom-left corner, mm.
        x_mm: f64,
        /// Y of the footprint's bottom-left corner, mm.
        y_mm: f64,
        /// The footprint's width, mm.
        width_mm: f64,
        /// The footprint's height, mm.
        height_mm: f64,
        /// The coordinate limit, mm.
        limit_mm: f64,
    },
    /// The picture's pixels could not be encoded as the PNG a bitmap
    /// stores.
    #[error(transparent)]
    Picture(#[from] dc_import::ImportError),
    /// A mesh file states no units and none was chosen (phase 7
    /// functional spec, capability 129): an STL or an OBJ.
    #[error(
        "the file does not say what its units are: choose millimetres or inches \
         (DreamCarve does not guess a size)"
    )]
    ModelUnits,
    /// A model was added to a stock with no thickness: its top goes at
    /// the stock top, and a depth is measured from it.
    #[error(
        "the stock has no thickness, so there is no stock top to place a model under: \
         set the stock's thickness first"
    )]
    ModelNeedsThickness,
    /// A model, in millimetres and as placed, reaches past the
    /// coordinate limit.
    #[error(
        "model `{name}` reaches beyond {limit_mm} mm from the origin: check its units, \
         or make it smaller"
    )]
    ModelOutOfRange {
        /// The model's name.
        name: String,
        /// The limit, mm.
        limit_mm: f64,
    },
    /// A model has no height as it stands, or was given none.
    #[error("model `{name}` would have no height: its top must be above its bottom")]
    ModelFlat {
        /// The model's name.
        name: String,
    },
    /// A setting of a model cannot be used.
    #[error("a model's `{field}` cannot be {value}: it must be {expected}")]
    ModelSetting {
        /// The setting, as the file names it.
        field: &'static str,
        /// The value given.
        value: f64,
        /// What it must be.
        expected: &'static str,
    },
    /// A mesh's setting was asked of a heightmap, or a heightmap's of a
    /// mesh.
    #[error("model `{name}` is not a {wanted}")]
    ModelKind {
        /// The model's name.
        name: String,
        /// What the setting belongs to: `mesh` or `heightmap`.
        wanted: &'static str,
    },
    /// The project has no model with this id.
    #[error("the project has no model `{id}`")]
    UnknownModel {
        /// The id that was named.
        id: ModelId,
    },
    /// No model has this name or id.
    #[error("the project has no model named `{name}`")]
    NoModelNamed {
        /// The name that was given.
        name: String,
    },
    /// Several models have this name.
    #[error("{} models are named `{name}`: name one by its id ({})", ids.len(), ids.join(", "))]
    ModelNameShared {
        /// The name that was given.
        name: String,
        /// The ids of the models that have it.
        ids: Vec<String>,
    },
    /// An instance that places no model was named as one that does.
    #[error("`{id}` is not an instance of a model")]
    NotAModel {
        /// The instance.
        id: InstanceId,
    },
    /// An instance was named with a model it does not place.
    #[error("`{instance}` is not an instance of model `{model}`")]
    NotAnInstanceOf {
        /// The instance.
        instance: InstanceId,
        /// The model.
        model: ModelId,
    },
    /// An instance of a model lacks one of its two heights.
    #[error("instance `{id}` of a model has no top or no bottom")]
    ModelWithoutHeights {
        /// The instance.
        id: InstanceId,
    },
    /// Models were placed for a project that has since taken their ids.
    #[error("the project already has `{id}`: place the model again")]
    ModelIdTaken {
        /// The id.
        id: String,
    },
    /// A model that has no source file was asked to follow one.
    #[error("model `{name}` has no source file to follow: relink it first")]
    ModelWithoutSource {
        /// The model's name.
        name: String,
    },
    /// No model of the project was read from this file
    /// ([`crate::model::update`]).
    #[error("no model of the project was read from `{path}`")]
    NoModelFrom {
        /// The file, as a project records it.
        path: String,
    },
    /// A model's file is now of the other kind: a mesh's a picture, or a
    /// heightmap's a mesh ([`crate::model::update`]).
    #[error(
        "`{path}` is now a {now}, and model `{name}` is a {was}: an update keeps a model's \
         kind; add the file as a new model instead"
    )]
    ModelKindChanged {
        /// The file, as the project records it.
        path: String,
        /// The model's name.
        name: String,
        /// What the model is: `mesh` or `heightmap`.
        was: &'static str,
        /// What the file now holds: `mesh` or `picture of heights`.
        now: &'static str,
    },
    /// An update was worked out for a model that has changed since
    /// ([`crate::model::apply_update`]).
    #[error("model `{name}` has changed since its file was read: read the file again")]
    ModelChangedSince {
        /// The model's name.
        name: String,
    },
    /// A stored model cannot be read.
    #[error(transparent)]
    Model(#[from] dc_project::LoadError),
    /// Tabs were asked for a Profile that holds no tab request
    /// ([`crate::tabs::place_request`]).
    #[error("operation `{op}` has no tab request to place")]
    NoTabRequest {
        /// The Profile.
        op: OperationId,
    },
    /// Placing tabs failed in `dc-cam`.
    #[error(transparent)]
    Cam(#[from] CamError),
    /// The project has no bottom side to work out ([`crate::sides`]): one
    /// side, or a stock that cannot be turned over.
    #[error(transparent)]
    Side(#[from] dc_project::SideError),
    /// *Centre in thickness* was asked of a model that has no edge line
    /// to centre: a heightmap, or an instance that cannot be placed
    /// ([`crate::model::ModelEdit::CentreInThickness`]).
    #[error(
        "model `{name}` has no edge line to centre in the thickness: only a mesh placed with \
         its top and its bottom has one"
    )]
    NoEdgeLine {
        /// The model's name.
        name: String,
    },
    /// Centred on its edge line, a model would stand out of the stock
    /// ([`crate::model::ModelEdit::CentreInThickness`]).
    #[error(
        "model `{name}` would stand {above_mm:.3} mm above the stock top and {below_mm:.3} mm \
         below its bottom with its edge line half way up: make the stock thicker, or the model \
         smaller"
    )]
    CentredOutOfStock {
        /// The model's name.
        name: String,
        /// How far its top would be above the stock top, mm; 0 if not.
        above_mm: f64,
        /// How far its bottom would be below the stock bottom, mm; 0 if
        /// not.
        below_mm: f64,
    },
    /// *Centre in thickness* was asked of a model taller than the stock
    /// is thick ([`crate::model::ModelEdit::CentreInThickness`]): it
    /// cannot be inside the stock however it is placed.
    #[error(
        "model `{name}` is {height_mm:.3} mm tall, taller than the stock's {thickness_mm:.3} mm: \
         make the stock thicker, or the model smaller"
    )]
    ModelTallerThanStock {
        /// The model's name.
        name: String,
        /// Its height as placed, mm.
        height_mm: f64,
        /// The stock's thickness, mm.
        thickness_mm: f64,
    },
    /// An alignment hole's diameter is not a length above 0
    /// ([`crate::sides::alignment_holes`]).
    #[error("an alignment hole's diameter must be a length above 0 mm, not {diameter_mm}")]
    AlignmentHoleDiameter {
        /// The diameter asked for, mm.
        diameter_mm: f64,
    },
    /// No pair of alignment holes of this diameter fits on the stock,
    /// clear of its edge and of every outline, with its mirror image
    /// ([`crate::sides::alignment_holes`]).
    #[error(
        "there is no room for alignment holes of {diameter_mm} mm: each hole and its mirror \
         image across the flip line must be clear of the stock's edge and of every outline; \
         try a smaller diameter, or make room beside the parts"
    )]
    NoRoomForAlignmentHoles {
        /// The diameter asked for, mm.
        diameter_mm: f64,
    },
}
