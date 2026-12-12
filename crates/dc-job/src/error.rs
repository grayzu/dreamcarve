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
        "the file does not say what its units are: choose millimeters or inches \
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
    /// An EPS, PostScript or DXF file given as a model (contour heightmap
    /// addendum, capability 187): refused by its name, before a byte is
    /// read.
    #[error(
        "{name} is {format}, which DreamCarve does not read as a model: layered maps are read \
         as SVG. Most such designs also come as SVG; if this one does not, open it in a free \
         vector program you run, such as Inkscape, and save it as plain SVG (the Models chapter \
         of the user guide has the steps).{drawing}"
    )]
    ModelFormatRefused {
        /// The file's name.
        name: String,
        /// `an EPS file`, `a PostScript file` or `a DXF file`.
        format: &'static str,
        /// What else the file can be, said after: for a DXF, that *Add
        /// Drawing* reads it as shapes.
        drawing: &'static str,
    },
    /// A contour heightmap's files are not on one page (capability 173,
    /// `contour_files_page_differs`).
    #[error(
        "contour_files_page_differs: {other} is on a page of {other_w_mm:.2} × {other_h_mm:.2} mm \
         and {first} on {first_w_mm:.2} × {first_h_mm:.2} mm; the files of one model must share \
         one page, within 0.01 mm, so their layers register"
    )]
    ContourPagesDiffer {
        /// The first file's name.
        first: String,
        /// Its page, mm.
        first_w_mm: f64,
        /// Its page's height, mm.
        first_h_mm: f64,
        /// The file whose page differs.
        other: String,
        /// Its page, mm.
        other_w_mm: f64,
        /// Its page's height, mm.
        other_h_mm: f64,
    },
    /// A change to a contour heightmap's regions that cannot be made: a
    /// region it has no row for, an order that is not its regions', or
    /// the last region left out.
    #[error("region `{key}` {problem}")]
    ContourRegion {
        /// The region's key, or what was asked.
        key: String,
        /// What is wrong.
        problem: &'static str,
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
