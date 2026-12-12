// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Errors from toolpath generation (`docs/specs/phase-1/design.md`,
//! "Algorithms → Profile contour"). An error means the toolpath cannot be
//! trusted, so none is produced.

use dc_geometry::{GeometryError, Point3};
use dc_project::{
    BitmapError, BitmapId, CuttingLimit, DefinitionId, InstanceId, ModelError, ModelId,
    OperationId, TabId, ToolId,
};
use std::fmt;

use crate::{Overhang, StockEdge};

/// Which rate a tool is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedField {
    /// `feed_mm_min`, the cutting feed.
    Feed,
    /// `plunge_mm_min`, the descent feed.
    Plunge,
}

impl fmt::Display for FeedField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Feed => "feed rate (feed_mm_min)",
            Self::Plunge => "plunge rate (plunge_mm_min)",
        })
    }
}

/// One target shape: profile `profile` (0-based, in the definition's
/// order) of the feature instance `instance`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeRef {
    /// The instance the shape belongs to.
    pub instance: InstanceId,
    /// The instance's name, as the user sees it.
    pub instance_name: String,
    /// Index of the profile within the instance's definition.
    pub profile: usize,
}

impl fmt::Display for ShapeRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` (instance `{}`, profile {})",
            self.instance_name, self.instance, self.profile
        )
    }
}

/// What is wrong with a [`crate::CutBlock`] a generator handed to
/// [`crate::sequence`](fn@crate::sequence).
#[derive(Debug, Clone, PartialEq)]
pub enum BlockProblem {
    /// A cut or descent move ends below the block's pass Z.
    MoveBelowPass {
        /// The block's pass Z, mm.
        z_mm: f64,
        /// The lowest move end, mm.
        lowest_mm: f64,
    },
    /// The shape's passes are not the consecutive integers from 0.
    PassesNotConsecutive {
        /// The pass indices the shape's blocks carry, sorted.
        passes: Vec<usize>,
    },
    /// The block has no descent moves, so it plunges, but its descent
    /// starts away from its entry.
    PlungeAwayFromEntry,
    /// The block's entry Z is below its pass Z, its deepest (security
    /// review H1).
    EntryBelowPass {
        /// The block's pass Z, mm.
        z_mm: f64,
        /// The block's entry Z, mm.
        entry_z_mm: f64,
    },
    /// The block's first cut does not start at its entry at its entry Z:
    /// its descent ends elsewhere.
    FirstCutAwayFromEntry {
        /// Where the descent ends, mm, so where the first cut starts.
        start: Point3,
    },
}

/// Why a carve's clearing pass cannot run ([`CamError::ClearingInvalid`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearingProblem {
    /// The carve has no flat depth, so no floor to clear.
    NoFlatDepth,
    /// The tool is not a flat end mill.
    NotEndMill {
        /// The cutter in words, such as `a V-bit`.
        cutter: &'static str,
    },
    /// No tool of the project has the id.
    UnknownTool,
}

impl fmt::Display for ClearingProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFlatDepth => f.write_str(
                "the carve has no flat depth, so it has no floor to clear; set flat_depth_mm or remove the clearing passes",
            ),
            Self::NotEndMill { cutter } => write!(
                f,
                "the tool is {cutter}; a clearing pass needs a flat end mill"
            ),
            Self::UnknownTool => f.write_str("the project has no tool with that id"),
        }
    }
}

/// Why a Photo V-Carve's setting cannot be cut
/// ([`CamError::PhotoSetting`], format 27).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PhotoProblem {
    /// The value is unset. It is never defaulted.
    Unset,
    /// The value is outside its range, given in words (`above 0`).
    OutOfRange {
        /// The range, in words.
        range: &'static str,
    },
    /// The grooves would take more than
    /// [`crate::photo::MAX_PHOTO_MOVES`] moves,
    /// counted before anything is allocated.
    TooManyMoves {
        /// How many moves the grooves would take, at least.
        moves: f64,
        /// [`crate::photo::MAX_PHOTO_MOVES`].
        limit: usize,
    },
}

/// The message of [`CamError::PhotoSetting`].
fn photo_setting(
    op: &OperationId,
    field: &str,
    value: Option<f64>,
    problem: &PhotoProblem,
) -> String {
    let value = value.map_or_else(|| "unset".to_owned(), |v| v.to_string());
    match problem {
        PhotoProblem::Unset => {
            format!("operation `{op}` has no {field}; export fails until it is set")
        }
        PhotoProblem::OutOfRange { range } => {
            format!("operation `{op}` has {field} {value}; it must be {range}")
        }
        PhotoProblem::TooManyMoves { moves, limit } => format!(
            "operation `{op}` would carve its picture in about {moves:.0} moves with {field} {value}, more than the {limit} a Photo V-Carve may make; raise sample_mm or line_spacing_fraction, or make the picture smaller"
        ),
    }
}

impl fmt::Display for BlockProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MoveBelowPass { z_mm, lowest_mm } => {
                write!(
                    f,
                    "a move ends at Z {lowest_mm} mm, below the pass Z {z_mm} mm"
                )
            }
            Self::PassesNotConsecutive { passes } => {
                write!(f, "its passes {passes:?} are not consecutive from 0")
            }
            Self::PlungeAwayFromEntry => f.write_str("a plunge starts away from the entry point"),
            Self::EntryBelowPass { z_mm, entry_z_mm } => {
                write!(
                    f,
                    "its entry Z {entry_z_mm} mm is below the pass Z {z_mm} mm"
                )
            }
            Self::FirstCutAwayFromEntry { start } => {
                write!(
                    f,
                    "its first cut starts at ({}, {}, {}) mm, not at its entry point and Z",
                    start.x, start.y, start.z
                )
            }
        }
    }
}

/// Why a tool cannot cut a surface ([`CamError::SurfaceCutter`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceCutterProblem {
    /// A drill or an engraving bit: the first has no shape a surface
    /// could be followed with, and the second records none.
    NoShape,
    /// A tapered ball nose with its tip diameter, taper or flute length
    /// unset or out of range, or a cutting diameter not above its tip.
    TaperedBallNoseUnusable,
}

/// What is wrong with a surface operation's target
/// ([`CamError::SurfaceTarget`]).
#[derive(Debug, Clone, PartialEq)]
pub enum SurfaceTargetProblem {
    /// The instance's definition names no model: it is a shape.
    NotModel,
    /// The definition names a model the project does not have.
    ModelMissing {
        /// The model named.
        model: ModelId,
    },
    /// The instance lacks its top or its bottom, or its top is not above
    /// its bottom, so the model has no height on the stock.
    NoHeights,
    /// The model itself has no height: every point of it is at one
    /// level, and it cannot be stretched between a bottom and a top.
    Flat,
    /// The instance's transform cannot be undone, so no point of the
    /// stock can be found in the model.
    NotPlaceable,
    /// The model's stored geometry cannot be read.
    Unreadable(ModelError),
}

impl fmt::Display for SurfaceTargetProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotModel => f.write_str("which is a shape and not a model"),
            Self::ModelMissing { model } => {
                write!(f, "whose model `{model}` is not in the project")
            }
            Self::NoHeights => f.write_str(
                "which needs its top and its bottom set, the top above the bottom (z_top_mm, z_bottom_mm)",
            ),
            Self::Flat => f.write_str("whose model has no height"),
            Self::NotPlaceable => {
                f.write_str("whose transform squashes it flat, so it cannot be placed")
            }
            Self::Unreadable(reason) => write!(f, "whose model cannot be read: {reason}"),
        }
    }
}

/// Why a model's tab cannot be left standing
/// ([`CamError::SurfaceModelTab`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelTabProblem {
    /// Its width or its thickness is not a size above 0, or it is
    /// thicker than the stock.
    Size,
    /// Its instance has no such profile, or the profile is not a closed
    /// outline that can be placed.
    NotOnOutline,
    /// It is as wide as its whole outline, or wider: that is a skin all
    /// round, which a negative *Past the edge line* leaves.
    WiderThanOutline,
    /// No edge line can be read where it stands: the model is a
    /// heightmap, or no mesh reaches the outline there.
    NoEdgeLine,
}

impl fmt::Display for ModelTabProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Size => {
                "its width and its thickness must each be above 0 and its thickness no more than the stock's"
            }
            Self::NotOnOutline => "it is on no closed outline of its model",
            Self::WiderThanOutline => {
                "it is as wide as its model's whole outline; make it narrower, or leave a skin with a negative Past the edge line"
            }
            Self::NoEdgeLine => {
                "its model has no edge line where it stands (a heightmap has none); delete the tab"
            }
        })
    }
}

/// The kind of model whose outline at a level has too many corners
/// ([`CamError::SurfaceTooDense`]): what the user can do about it
/// depends on what made the corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenseModel {
    /// A mesh: its triangles are cut where they are.
    Mesh,
    /// A heightmap from a picture, already read from a grid made as
    /// coarse as it may be.
    Picture,
    /// A contour heightmap: its drawing's curves, already thinned.
    Contour,
}

impl fmt::Display for DenseModel {
    /// What to do, as the message's last clause.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Mesh => "reduce the mesh in the program that made it, or cut a smaller part of it",
            Self::Picture => {
                "smooth the picture or use one with fewer pixels, or cut a smaller part of it"
            }
            Self::Contour => {
                "simplify the drawing's curves in the program that drew it, or carve a smaller part of it with the boundary Inside shapes"
            }
        })
    }
}

/// One end of a slope range as [`CamError::SurfaceSlopeInvalid`] says
/// it.
fn slope_end(slope_deg: Option<f64>) -> String {
    slope_deg.map_or_else(|| "unset".to_owned(), |deg| format!("{deg}°"))
}

/// The rest of [`CamError::SurfaceScallopOutOfRange`]'s rule, when the
/// tool's ball is what the height is not below.
fn below_ball(ball_radius_mm: Option<f64>) -> String {
    ball_radius_mm.map_or_else(String::new, |radius_mm| {
        format!(" and below the radius of the tool's ball, {radius_mm} mm")
    })
}

/// The message of [`CamError::SurfaceCutter`].
fn surface_cutter_message(tool: &str, cutter: &str, problem: SurfaceCutterProblem) -> String {
    match problem {
        SurfaceCutterProblem::NoShape => format!(
            "tool `{tool}` is {cutter}, which no surface operation cuts with; use an end mill, a ball nose, a V-bit or a tapered ball nose"
        ),
        SurfaceCutterProblem::TaperedBallNoseUnusable => format!(
            "tool `{tool}` is {cutter} with a value unset or out of range; set its tip diameter, taper per side and flute length, and a cutting diameter above its tip"
        ),
    }
}

/// Why a toolpath could not be generated.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CamError {
    /// The operation is a Surface Rough or a Surface Finish (format 33),
    /// and its generator is not built yet (phase 7, slices 10 and 11).
    /// An error, like any that stops generation, so nothing is exported
    /// for a project with one enabled.
    #[error(
        "operation `{name}` (`{op}`) is a {kind}, which this build of DreamCarve cannot cut yet; nothing is exported while it is enabled"
    )]
    SurfaceNotBuilt {
        /// The operation.
        op: OperationId,
        /// Its display name.
        name: String,
        /// The kind in words: `Surface Rough` or `Surface Finish`.
        kind: &'static str,
    },
    /// A carve on the model's surface (carved-inlay addendum, capability
    /// 208) comes after no enabled Surface Finish on its face that names
    /// its models and cuts the design's area, so its V-bit would meet
    /// uncut stock. `finish` is the finish that names them but does not
    /// reach every point of the area, when there is one.
    #[error(
        "operation `{op}` carves on the model's surface, but {}; carve the surface first: put it after a Surface Finish of those models that covers the design",
        match finish {
            Some(f) => format!("Surface Finish `{f}` does not cut all of the design's area"),
            None => "no enabled Surface Finish before it names its models".to_owned(),
        }
    )]
    InlaySurfaceNotCarved {
        /// The carve.
        op: OperationId,
        /// The finish that names the models but falls short, if any.
        finish: Option<OperationId>,
    },
    /// A carve on the model's surface reaches off the models it names
    /// (capability 214): the design grown by the widest cut is not
    /// wholly over them.
    #[error(
        "operation `{op}` carves on the model's surface, but its design, with the width the bit cuts, reaches off the models at ({x_mm:.2}, {y_mm:.2}) mm; move the design onto the models or name the model under it"
    )]
    InlaySurfaceOffModel {
        /// The carve.
        op: OperationId,
        /// Where, mm.
        x_mm: f64,
        /// Where, mm.
        y_mm: f64,
    },
    /// The carved surface under a carve is steeper than its bit's flank
    /// can follow (capability 206): past `90° − α/2 − 5°`.
    #[error(
        "operation `{op}` carves on the model's surface, which is {slope_deg:.1}° steep at ({x_mm:.2}, {y_mm:.2}) mm, past the {limit_deg:.1}° its bit can follow without cutting outside the design; move the design to a flatter part, or use a narrower bit"
    )]
    InlaySurfaceTooSteep {
        /// The carve.
        op: OperationId,
        /// Where, mm.
        x_mm: f64,
        /// Where, mm.
        y_mm: f64,
        /// The slope there, degrees.
        slope_deg: f64,
        /// The steepest the bit allows, degrees.
        limit_deg: f64,
    },
    /// A V-Carve on the model's surface has a start depth: its depths
    /// are measured from the carved surface, so it has none.
    #[error(
        "operation `{op}` carves on the model's surface, which its depths are measured from, so its start depth must be 0, not {start_depth_mm} mm"
    )]
    InlaySurfaceStartDepth {
        /// The carve.
        op: OperationId,
        /// The start depth set, mm.
        start_depth_mm: f64,
    },
    /// The male board of an Inlay on the model's surface is thinner than
    /// its plug needs (capability 209): `Raise + (D − G) + P` and the
    /// carved surface's rise over the area.
    #[error(
        "operation `{op}` needs a male board at least {needed_mm:.2} mm thick for the plug's face, its walls and the Raise under them, and its board is {board_mm:.2} mm; use a thicker board or a smaller Raise"
    )]
    InlayMaleBoardTooThin {
        /// The Inlay.
        op: OperationId,
        /// The thickness needed, mm.
        needed_mm: f64,
        /// The board's, mm.
        board_mm: f64,
    },
    /// A set size of the male board of an Inlay on the model's surface is
    /// smaller than the area its face is carved over needs (capability
    /// 209).
    #[error(
        "operation `{op}` needs a male board at least {needed_x_mm:.0} × {needed_y_mm:.0} mm for the plug's face and room to hold it, and its board is {board_x_mm:.2} × {board_y_mm:.2} mm; leave the board's width and height unset to have them worked out, or set them larger"
    )]
    InlayMaleBoardSmall {
        /// The Inlay.
        op: OperationId,
        /// The width needed, mm.
        needed_x_mm: f64,
        /// The height needed, mm.
        needed_y_mm: f64,
        /// The board's width, mm.
        board_x_mm: f64,
        /// The board's height, mm.
        board_y_mm: f64,
    },
    /// S35: a run of a carve on the model's surface would put its tool
    /// below the carved surface outside the design, or below the floor
    /// inside it. A defect if a generator makes it; the export safety
    /// pass gives its own.
    #[error(
        "operation `{op}` would cut {below_mm:.3} mm below the carved surface or its floor at ({x_mm:.2}, {y_mm:.2}, {z_mm:.2}) mm, outside what it carves (S35); nothing was produced"
    )]
    CarveOffSurface {
        /// The carve.
        op: OperationId,
        /// Where, mm.
        x_mm: f64,
        /// Where, mm.
        y_mm: f64,
        /// Where, mm.
        z_mm: f64,
        /// How far below, mm.
        below_mm: f64,
    },
    /// A surface operation of a project cut from two sides cuts round a
    /// model with a tab ([`dc_project::ModelTab`]) it cannot leave
    /// standing (two-sided functional spec, capability 163 and S29). An
    /// error, like any that stops generation: the project says the tab
    /// holds the part, so the cut is not made without it. Validation
    /// reports a tab's size and its outline first (`model_tab_size`,
    /// `model_tab_not_on_model`).
    #[error(
        "operation `{op}` cannot leave tab `{tab}` of instance `{instance}` standing: {problem}; nothing is cut round a model whose tab would be cut away"
    )]
    SurfaceModelTab {
        /// The operation.
        op: OperationId,
        /// The tab.
        tab: TabId,
        /// The model's instance it stands on.
        instance: InstanceId,
        /// What is wrong with it.
        problem: ModelTabProblem,
    },
    /// A model that operations of both sides of a two-sided project cut
    /// round is joined to the standing stock by nothing once operation
    /// `op` is cut: no tab and no skin (two-sided functional spec,
    /// capability 164; S29). An error on the operation that frees it,
    /// which stops every export: a part loose under a spinning cutter is
    /// thrown. From [`crate::surface::holding`].
    #[error(
        "operation `{op}`: this cut would leave `{instance_name}` loose: add tabs round it, or leave a skin (nothing would join the model of instance `{instance}` to the stock once both sides are cut)"
    )]
    PartLoose {
        /// The operation after which nothing holds the model.
        op: OperationId,
        /// The operation's name.
        name: String,
        /// The model's instance.
        instance: InstanceId,
        /// The instance's name.
        instance_name: String,
    },
    /// A part of drawn shapes that operations of both sides of a
    /// two-sided project cut round is joined to the standing stock by
    /// nothing once operation `op` is cut: no tab and no skin
    /// (twins-and-through functional spec, capability 223; S36). An
    /// error on the operation that frees it, which stops every export.
    /// From [`crate::surface::holding`].
    #[error(
        "operation `{op}`: this cut would leave `{instance_name}` loose: add tabs to it, which both sides leave, or leave a skin (nothing would join the shape of instance `{instance}` to the stock once both sides are cut)"
    )]
    ShapeLoose {
        /// The operation after which nothing holds the part.
        op: OperationId,
        /// The shape's instance.
        instance: InstanceId,
        /// The instance's name.
        instance_name: String,
        /// The first Profile that cuts round it, whose tabs a one-sided
        /// project would give it; the window goes to the shape itself.
        profile: Option<OperationId>,
    },
    /// A surface operation's *Past the edge line* is not a number, where
    /// it is read: with the boundary *To the model's edge* in a project
    /// cut from two sides. Validation reports it first (`non_finite`).
    #[error("operation `{op}` has past_edge_mm {past_edge_mm}; it must be a number")]
    SurfacePastEdge {
        /// The operation.
        op: OperationId,
        /// The value.
        past_edge_mm: f64,
    },
    /// A bottom-side operation was given to a generator as the project
    /// holds it, not as its side's view has it
    /// ([`dc_project::Project::on_side`]): cut so, it would be the
    /// bottom side's cut in the top face, unmirrored (S30).
    #[error(
        "operation `{op}` is on the bottom side and was not given as its side's view has it; it is cut from the bottom side's view of the project, and nothing was produced"
    )]
    NotASideView {
        /// The operation.
        op: OperationId,
    },
    /// The operation names a tool the project does not contain.
    #[error("operation `{op}` uses tool `{tool}`, which is not in the project")]
    UnknownTool {
        /// The operation.
        op: OperationId,
        /// The missing tool id.
        tool: ToolId,
    },
    /// The operation targets an instance the project does not contain.
    #[error("operation `{op}` targets instance `{instance}`, which is not in the project")]
    UnknownInstance {
        /// The operation.
        op: OperationId,
        /// The missing instance id.
        instance: InstanceId,
    },
    /// An instance refers to a definition the project does not contain.
    #[error("instance `{instance}` uses definition `{definition}`, which is not in the project")]
    UnknownDefinition {
        /// The instance.
        instance: InstanceId,
        /// The missing definition id.
        definition: DefinitionId,
    },
    /// The tool lacks a rate the cut needs: unset, or not a positive
    /// number. Rates are never invented.
    #[error("tool `{tool}` has no usable {field}")]
    MissingFeed {
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique.
        tool_id: ToolId,
        /// Which rate is missing.
        field: FeedField,
    },
    /// The tool is not a flat end mill and the operation offsets by half
    /// the diameter: an Outside or Inside Profile, or a Pocket. Only a flat
    /// end mill cuts that offset at every depth, so any other cutter makes
    /// the part the wrong size. Validation reports this first.
    #[error(
        "operation `{op}` cuts with tool `{tool}`, {cutter}; offsetting by half the diameter needs a flat end mill, or the part comes out the wrong size"
    )]
    CutterNotFlat {
        /// The operation.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique.
        tool_id: ToolId,
        /// The cutter in words, such as `a V-bit`.
        cutter: &'static str,
    },
    /// Neither the operation nor its tool sets a step-down.
    #[error("operation `{op}` has no step-down and tool `{tool}` sets none")]
    MissingStepDown {
        /// The operation.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique.
        tool_id: ToolId,
    },
    /// Neither the Pocket nor its tool sets a step-over fraction.
    #[error("operation `{op}` has no step_over_fraction and tool `{tool}` sets none")]
    MissingStepOver {
        /// The operation.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique.
        tool_id: ToolId,
    },
    /// The step-over fraction in effect is not in (0, 1], or is so small
    /// that one pass would need more than [`crate::pocket::MAX_RINGS`]
    /// rings.
    #[error(
        "operation `{op}` has step-over fraction {step_over_fraction}; it must be more than 0 and at most 1"
    )]
    InvalidStepOver {
        /// The operation.
        op: OperationId,
        /// The fraction in effect.
        step_over_fraction: f64,
    },
    /// An offset V-Carve's `step_over_mm` is not more than 0, or is so
    /// small that a region would need more than
    /// [`crate::pocket::MAX_RINGS`] rings.
    #[error(
        "operation `{op}` has an offset step-over of {step_over_mm} mm; it must be more than 0 and leave at most 10000 rings in a shape"
    )]
    InvalidVCarveStepOver {
        /// The operation.
        op: OperationId,
        /// The step-over, mm.
        step_over_mm: f64,
    },
    /// The operation's entry has an angle outside (0, 45] degrees or a
    /// helix diameter fraction outside (0, 1]. Validation rejects both; the
    /// generator does not trust its callers.
    #[error("operation `{op}` has entry {field} {value}; it must be {range}")]
    InvalidEntry {
        /// The operation.
        op: OperationId,
        /// `angle_deg` or `diameter_fraction`.
        field: &'static str,
        /// The value set.
        value: f64,
        /// The allowed range, as the user reads it.
        range: &'static str,
    },
    /// The operation's lead has a radius that is not more than 0, a sweep
    /// outside (0, 180] degrees, or a negative overcut. Validation rejects
    /// each; the generator does not trust its callers.
    #[error("operation `{op}` has lead {field} {value}; it must be {range}")]
    InvalidLead {
        /// The operation.
        op: OperationId,
        /// `radius_mm`, `sweep_deg` or `overcut_mm`.
        field: &'static str,
        /// The value set.
        value: f64,
        /// The allowed range, as the user reads it.
        range: &'static str,
    },
    /// A raster Pocket's angle is not a number of degrees in [0, 180).
    /// Validation reports it at `strategy.raster.angle_deg`; the generator
    /// refuses it too rather than guess what was meant.
    #[error(
        "operation `{op}` has raster angle {angle_deg}°; it must be 0 or more and less than 180"
    )]
    InvalidRasterAngle {
        /// The operation.
        op: OperationId,
        /// The angle given, degrees.
        angle_deg: f64,
    },
    /// A helix entry on an On line, Left or Right Profile, which removes
    /// nothing but its own kerf, so no material is there to helix in.
    /// Validation reports it (`helix_needs_waste_side`); the generator
    /// refuses it too.
    #[error(
        "operation `{op}` cuts on the line or beside an open path and asks for a helix entry; a helix needs waste beside the cut, so use ramp or plunge"
    )]
    HelixNeedsWasteSide {
        /// The operation.
        op: OperationId,
    },
    /// The operation asks for something this build does not generate yet.
    /// Validation accepts it, so a project may carry it; export refuses it
    /// rather than cutting something else.
    #[error("operation `{op}` uses {feature}, which is not supported by this build yet")]
    NotSupportedYet {
        /// The operation.
        op: OperationId,
        /// The feature, as the user would name it (`a raster strategy`).
        feature: String,
    },
    /// A Pocket's `stock_to_leave_mm` is negative or not a number. Validation
    /// reports it too; a negative stock to leave would cut into the walls.
    #[error("operation `{op}` has stock_to_leave_mm {stock_to_leave_mm}; it must be 0 or more")]
    InvalidStockToLeave {
        /// The operation.
        op: OperationId,
        /// The stock to leave given, mm.
        stock_to_leave_mm: f64,
    },
    /// A rest Pocket's `rest_of` is not an earlier enabled Pocket with the
    /// same targets. Validation reports it too; the generator refuses it
    /// rather than guess what the reference left.
    #[error(
        "operation `{op}` rests on `{rest_of}`, which is not an earlier enabled Pocket with the same targets; no toolpath was produced"
    )]
    RestOfInvalid {
        /// The rest operation.
        op: OperationId,
        /// The operation it names.
        rest_of: OperationId,
    },
    /// A rest rough's `rest_of`, or that of a rough it rests on, is not
    /// an earlier enabled Surface Rough with the same targets on the same
    /// side (rest-rough spec, capability 224). Validation reports it too;
    /// the generator refuses it rather than guess what was left.
    #[error(
        "operation `{op}` rests on `{rest_of}`, which is not an earlier enabled Surface Rough with the same targets on the same side; no toolpath was produced"
    )]
    SurfaceRestOfInvalid {
        /// The rest rough.
        op: OperationId,
        /// The operation it names.
        rest_of: OperationId,
    },
    /// A Pocket's cuts would leave its region or enter an island (S9): the
    /// tool's footprint along the toolpath covers `area_mm2` of material
    /// the operation must not touch. A defect in the generator, never in
    /// the user's project.
    #[error(
        "operation `{op}` would cut {area_mm2:.3} mm² outside the material of {shape}; no toolpath was produced"
    )]
    OffMaterial {
        /// The operation.
        op: OperationId,
        /// The pocket's outline.
        shape: ShapeRef,
        /// How much of the footprint lies off the material, mm².
        area_mm2: f64,
    },
    /// The step-down in effect is not a positive number, or is so small
    /// that the depth would need more than
    /// [`crate::passes::MAX_PASSES`] passes.
    #[error(
        "operation `{op}` has step-down {step_down_mm} mm; it must be more than 0 and give at most {max} passes",
        max = crate::passes::MAX_PASSES
    )]
    InvalidStepDown {
        /// The operation.
        op: OperationId,
        /// The step-down in effect, mm.
        step_down_mm: f64,
    },
    /// The stock thickness is unset. Validation reports this first; it is
    /// never defaulted.
    #[error("the stock has no thickness_mm; export fails until it is set")]
    MissingThickness,
    /// The operation's depth is unset. Validation reports this first; it is
    /// never defaulted.
    #[error("operation `{op}` has no depth_mm; export fails until it is set")]
    MissingDepth {
        /// The operation.
        op: OperationId,
    },
    /// The operation's depth is *To the middle* in a project cut from one
    /// side (twins-and-through functional spec, capability 195).
    /// Validation reports it first (`depth_middle_one_sided`); the
    /// operation is not generated.
    #[error("operation `{op}`: To the middle needs two sides; it is not generated")]
    DepthNeedsTwoSides {
        /// The operation.
        op: OperationId,
    },
    /// The cut depth is not a positive number.
    #[error("operation `{op}` has depth {depth_mm} mm; it must be more than 0")]
    InvalidDepth {
        /// The operation.
        op: OperationId,
        /// The depth from stock top, mm.
        depth_mm: f64,
    },
    /// Safe Z is not above the stock top.
    #[error("operation `{op}` has safe Z {safe_z_mm} mm above the stock; it must be more than 0")]
    InvalidSafeZ {
        /// The operation.
        op: OperationId,
        /// Safe Z above the stock top, mm.
        safe_z_mm: f64,
    },
    /// The tool's diameter is not a positive number.
    #[error("tool `{tool}` has diameter {diameter_mm} mm; it must be more than 0")]
    InvalidToolDiameter {
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique.
        tool_id: ToolId,
        /// The diameter, mm.
        diameter_mm: f64,
    },
    /// The cut would go deeper than the stock plus the operation's
    /// through-cut allowance.
    #[error(
        "operation `{op}` cuts {depth_mm} mm deep, but the stock and through-cut allowance permit {limit_mm} mm"
    )]
    BelowMaterialBottom {
        /// The operation.
        op: OperationId,
        /// Requested depth from stock top, mm.
        depth_mm: f64,
        /// Stock thickness plus through-cut allowance, mm.
        limit_mm: f64,
    },
    /// The cutter would leave the stock: the operation's swept extent,
    /// toolpath plus tool radius, runs past a stock edge.
    #[error("operation `{op}` cuts off the stock: {overhang}")]
    OffStock {
        /// The operation.
        op: OperationId,
        /// How far past each edge, mm.
        overhang: Overhang,
    },
    /// Two target shapes cross: they overlap without one containing the
    /// other, so neither part-and-hole nor separate parts describes them.
    /// This is `GeometryError::ContoursCross` with its input indices mapped
    /// back to the shapes the user drew.
    #[error(
        "shapes {first} and {second} cross each other; separate them or merge them into one shape"
    )]
    TargetsCross {
        /// The earlier shape in target order.
        first: ShapeRef,
        /// The later shape in target order.
        second: ShapeRef,
    },
    /// A Profile's cut along one line of a region comes too close to
    /// another line of the same region: the band between them (an outline
    /// and an island or hole in it, or two of those) is narrower than the
    /// tool. Inside, the band is waste and the cutter would cut into the
    /// material the Profile keeps beyond the other line; On line,
    /// the band is the part, and the two lines' cuts would cut through it,
    /// as they would beside an open path drawn in the part, away
    /// from where the two lines meet. `shape` is the one drawn first; `other` is boxed to keep
    /// the error small.
    #[error(
        "operation `{op}` cuts {shape} and {other}, but the band between them is {band_mm:.3} mm wide, narrower than its {diameter_mm} mm tool, so the bit would cut into material the Profile keeps; no toolpath was produced"
    )]
    BandNarrowerThanTool {
        /// The operation.
        op: OperationId,
        /// One line of the band, the one drawn first.
        shape: ShapeRef,
        /// The other line.
        other: Box<ShapeRef>,
        /// The narrowest distance between the two lines, mm.
        band_mm: f64,
        /// The tool's diameter, mm.
        diameter_mm: f64,
    },
    /// An On line Profile's part is narrower than the tool everywhere: every
    /// point of it lies within the tool radius of its lines (the part
    /// shrunk by the radius is empty), so the cut along them removes the
    /// whole part. `shape` is the part's outline.
    #[error(
        "operation `{op}` cuts {shape} On line, but the part is nowhere as wide as its {diameter_mm} mm tool, so the bit would remove the whole part; cut it Outside, or use Engrave to mark it; no toolpath was produced"
    )]
    PartNarrowerThanTool {
        /// The operation.
        op: OperationId,
        /// The part's outline.
        shape: ShapeRef,
        /// The tool's diameter, mm.
        diameter_mm: f64,
    },
    /// A Profile's last pass has a stock to leave that is not more than 0 and
    /// at most a third of the bit's diameter, or a thickness that is not
    /// more than 0 and at most the depth. Validation rejects both;
    /// the generator does not trust its callers.
    #[error("operation `{op}` has last_pass.{field} {value} mm; it must be {range}")]
    InvalidLastPass {
        /// The operation.
        op: OperationId,
        /// `stock_to_leave_mm` or `thickness_mm`.
        field: &'static str,
        /// The value set, mm.
        value: f64,
        /// The allowed range, as the user reads it.
        range: String,
    },
    /// A Profile that cuts On line has a last pass: it cuts with
    /// both flanks, so it leaves no wall to take the stock to leave off.
    /// Validation rejects it; the generator refuses it too. (changed in
    /// Left and Right take a last pass.)
    #[error(
        "operation `{op}` has a last_pass but cuts on the line; a last pass needs a wall to take the stock to leave off, so set last_pass to null or cut Inside, Outside, Left or Right"
    )]
    LastPassNeedsSide {
        /// The operation.
        op: OperationId,
    },
    /// A Profile with a last pass stock to leave cuts two lines closer
    /// than its passes before the last need, `needed_mm`. Inside, two
    /// lines of one region need the tool and the stock to leave on both,
    /// `diameter + 2 · stock to leave`: those passes, `stock_to_leave_mm` farther
    /// from each line, would cut into the skin the other line's passes
    /// leave, or into the part. Between two regions (a part and another
    /// part, or one inside another's hole) the passes need
    /// `diameter + stock to leave`, or they would come within the radius of the
    /// other part. `shape` is the one drawn first; `other`
    /// is boxed to keep the error small.
    #[error(
        "operation `{op}` cuts {shape} and {other} with a {stock_to_leave_mm} mm last pass stock to leave, but the gap between them is {band_mm:.3} mm, narrower than the {needed_mm:.3} mm its {diameter_mm} mm tool and the stock to leave need there, so the passes before the last would cut into material the Profile keeps; make last_pass.stock_to_leave_mm smaller or set last_pass to null; no toolpath was produced"
    )]
    BandNarrowerThanStockToLeave {
        /// The operation.
        op: OperationId,
        /// One line of the band, the one drawn first.
        shape: ShapeRef,
        /// The other line.
        other: Box<ShapeRef>,
        /// The narrowest distance between the two lines, mm.
        band_mm: f64,
        /// The tool's diameter, mm.
        diameter_mm: f64,
        /// The last pass stock to leave, mm.
        stock_to_leave_mm: f64,
        /// The gap the passes before the last need, mm.
        needed_mm: f64,
    },
    /// #284, #310 review, changed in #324: somewhere the passes before the
    /// last on `shape` skip material the last pass would then cut whole at
    /// full depth: a neck, slot, notch, inlet or small hole wider than the
    /// tool but narrower than the tool plus the stock to leave on both sides,
    /// which they bridge (refused once the last pass would take off more
    /// than a square corner's `√2` times the stock to leave there), or a tip so
    /// narrow that the last pass would take off more than a third of the
    /// tool (or `√2` times the stock to leave, if more) where they stop short.
    /// A corner whose wedge is thinner than that is cut.
    #[error(
        "operation `{op}` cuts {shape} with a {stock_to_leave_mm} mm last pass stock to leave, but somewhere the passes before the last cannot follow it and the last pass would cut what they skip at full depth: a notch, slot, neck or hole that fits its {diameter_mm} mm tool but not the tool plus the stock to leave on both sides, or a tip so narrow that the last pass would take off more than a third of the tool there; make last_pass.stock_to_leave_mm smaller or set last_pass to null; no toolpath was produced"
    )]
    ShapeNarrowerThanStockToLeave {
        /// The operation.
        op: OperationId,
        /// The shape the stock passes cannot follow.
        shape: ShapeRef,
        /// The tool's diameter, mm.
        diameter_mm: f64,
        /// The last pass stock to leave, mm.
        stock_to_leave_mm: f64,
    },
    /// A Left or Right Profile's cut beside one open path comes within the
    /// tool radius of another line of the operation, or of the strip one
    /// radius wide that a line keeps on the side away from its own cut:
    /// the bit would cut into material the drawing keeps. `shape`
    /// and `other` are in drawing order and may be the same path, whose
    /// cut reaches what it keeps further along. `other` is boxed to keep
    /// the error small.
    #[error(
        "operation `{op}` cuts beside {shape} and {other}, but a cut comes within the {diameter_mm} mm tool's radius of one of them or of the material it keeps, so the bit would cut into the part; join lines that meet into one path, move them apart, or check which side each is cut on; no toolpath was produced"
    )]
    CutsIntoKeptSide {
        /// The operation.
        op: OperationId,
        /// One of the two paths, the one drawn first.
        shape: ShapeRef,
        /// The other path.
        other: Box<ShapeRef>,
        /// The tool's diameter, mm.
        diameter_mm: f64,
    },
    /// A Left or Right Profile's passes before the last, `stock_to_leave_mm`
    /// farther from each open path than its last pass, come within the
    /// tool radius plus the stock to leave of another line of the operation,
    /// or of the strip one radius wide that a line keeps on its part side:
    /// they would take that line's skin, which its own last pass is to cut,
    /// or cut into the part. This is [`CamError::CutsIntoKeptSide`]'s rule
    /// with the radius grown by the stock to leave, as Inside's band rule needs
    /// `diameter + 2 · stock to leave` ([`CamError::BandNarrowerThanStockToLeave`]).
    /// `shape` and `other` are in drawing order and may be the same path;
    /// `other` is boxed to keep the error small.
    #[error(
        "operation `{op}` cuts beside {shape} and {other} with a {stock_to_leave_mm} mm last pass stock to leave, but a pass before the last comes within the {diameter_mm} mm tool's radius plus the stock to leave of one of them or of the material it keeps, so it would cut the skin that line's last pass takes off, or the part; move the lines apart, make last_pass.stock_to_leave_mm smaller or set last_pass to null; no toolpath was produced"
    )]
    StockToLeaveCutsIntoKeptSide {
        /// The operation.
        op: OperationId,
        /// One of the two paths, the one drawn first.
        shape: ShapeRef,
        /// The other path.
        other: Box<ShapeRef>,
        /// The tool's diameter, mm.
        diameter_mm: f64,
        /// The last pass stock to leave, mm.
        stock_to_leave_mm: f64,
    },
    /// A Left or Right Profile's cut beside an open path has no room
    /// at one of the path's ends. The segment that ends there is too short
    /// for the tool, plus the last pass stock to leave when `stock_to_leave_mm` is
    /// set, to cut beside it: on the inside of the turn before it, the cut
    /// beside the earlier segment reaches past the normal through the end
    /// vertex, where every cut must stop (A8, "Ends"), and into the strip
    /// the path keeps or the part past its end. `shape` is boxed to keep
    /// the error small.
    #[error(
        "operation `{op}` cuts beside {shape}, but the segment ending at its vertex {vertex} is {length_mm:.3} mm long, too short for its {diameter_mm} mm tool{} to cut beside it: the cut would reach past the path's end into the part; lengthen or remove that segment, cut the other side, or use a smaller tool; no toolpath was produced",
        with_stock_to_leave(*.stock_to_leave_mm)
    )]
    EndSegmentHasNoRoom {
        /// The operation.
        op: OperationId,
        /// The open path.
        shape: Box<ShapeRef>,
        /// The end vertex, 0-based in the path as drawn: 0 for its first,
        /// one less than its vertex count for its last.
        vertex: usize,
        /// The length of the segment that ends there, mm.
        length_mm: f64,
        /// The tool's diameter, mm.
        diameter_mm: f64,
        /// The last pass stock to leave, mm, when only the passes before the
        /// last have no room.
        stock_to_leave_mm: Option<f64>,
    },
    /// A target shape cannot be used: it encloses no area, crosses itself, or its
    /// instance transform collapses it or distorts its arcs.
    #[error("shape {shape} cannot be cut: {source}")]
    InvalidTarget {
        /// The shape.
        shape: ShapeRef,
        /// What is wrong with it.
        source: GeometryError,
    },
    /// The operation's tab settings cannot be cut: a width or height that
    /// is not a positive number, or a distance that is not finite.
    #[error("operation `{op}` has tab {field} {value_mm} mm; it must be a positive number")]
    InvalidTab {
        /// The operation.
        op: OperationId,
        /// Which setting: `width_mm`, `height_mm`, or `distances_mm[i]`.
        field: String,
        /// The value, mm.
        value_mm: f64,
    },
    /// Tabs were asked for an operation the project does not have.
    #[error("operation `{op}` is not in the project")]
    UnknownOperation {
        /// The operation asked for.
        op: OperationId,
    },
    /// Tabs were asked for an operation that is not a Profile, which is
    /// the only operation that cuts round tabs.
    #[error("operation `{op}` is a {kind} operation; only a Profile cuts tabs")]
    TabsNeedProfile {
        /// The operation.
        op: OperationId,
        /// Its kind, as the file tags it.
        kind: &'static str,
    },
    /// A Drill setting cannot be cut: a chip-break gap that is not a
    /// positive number, or a dwell that is negative or not finite.
    #[error("operation `{op}` has {field} {value}; it must be a non-negative number")]
    InvalidDrillSetting {
        /// The operation.
        op: OperationId,
        /// Which setting: `gap_mm` or `dwell_s`.
        field: &'static str,
        /// The value as set.
        value: f64,
    },
    /// A Bore setting the generator cannot cut (format 18): a pitch that is
    /// not positive, above the tool's step-down, or too fine for the
    /// program's decimal places or for [`crate::entry::MAX_DESCENT_MOVES`],
    /// or a stock to leave that is negative. Validation reports the first two
    /// before export.
    #[error("operation `{op}` has {field} {value}; {expected}")]
    InvalidBoreSetting {
        /// The operation.
        op: OperationId,
        /// Which setting: `pitch_mm` or `stock_to_leave_mm`.
        field: &'static str,
        /// The value in effect.
        value: f64,
        /// What it must be, in words.
        expected: &'static str,
    },
    /// A generator produced a cut block the sequencer cannot trust. This
    /// is a defect in the generator, never in the user's project.
    #[error("shape {shape}, pass {pass}: {problem}")]
    InvalidBlock {
        /// The block's shape.
        shape: ShapeRef,
        /// The block's pass index.
        pass: usize,
        /// What is wrong.
        problem: BlockProblem,
    },
    /// A generator found its own working data inconsistent: something it
    /// built itself and looks up cannot be missing, and was (code review
    /// finding 1.2). A defect in DreamCarve, never in the user's project.
    /// Generation stops, because carrying on would drop a cutting pass or
    /// cut from an invented point or depth.
    #[error("{}", internal_message(op.as_ref(), what))]
    Internal {
        /// The operation being generated. `None` only where the code that
        /// found the defect is not told it (the sequencer) and no
        /// generator has named it since (`CamError::for_op`).
        op: Option<OperationId>,
        /// The invariant that did not hold, in words.
        what: &'static str,
    },
    /// A V-Carve's tool is not a V-bit (format 20, `v_carve_needs_v_bit`):
    /// its depth follows the bit's angle, which only a V-bit has.
    /// Validation reports this first.
    #[error(
        "operation `{op}` carves with tool `{tool}`, {cutter}; a V-Carve needs a V-bit, whose angle sets the depth"
    )]
    VCarveNeedsVBit {
        /// The operation.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique.
        tool_id: ToolId,
        /// The cutter in words, such as `an end mill`.
        cutter: &'static str,
    },
    /// A V-Carve's tapered ball nose has a value unset or out of range:
    /// its tip diameter, taper per side or flute length,
    /// or a cutting diameter not above its tip, so it has no profile to
    /// carve with. Validation reports which first (`tool_value_unset`,
    /// `tapered_ball_nose_range`).
    #[error(
        "operation `{op}` carves with tool `{tool}`, a tapered ball nose with a value unset or out of range; set its tip diameter, taper per side and flute length, and a cutting diameter above its tip"
    )]
    TaperedBallNoseUnusable {
        /// The operation.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
    },
    /// A V-bit's included angle is not above 0° and below 180°
    /// (`v_bit_angle_range`). Validation reports this first.
    #[error(
        "tool `{tool}` has an included angle of {angle_deg}°; it must be above 0° and below 180°"
    )]
    VBitAngleRange {
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The angle given, degrees.
        angle_deg: f64,
    },
    /// A V-bit's flanks would be engaged deeper than its cone is tall, so
    /// its shank would cut (`v_bit_cone_exceeded`):
    /// the engagement counts from the stock top, or from the start plane
    /// when an enabled earlier Pocket has cleared it, down to the carve's
    /// deepest point in `shape`. For a tapered ball nose
    /// the limit is its cutting height, the lower of its flute length and
    /// the height where its cone reaches its cutting diameter, and `limit`
    /// says which.
    #[error("{}", cone_exceeded_message(op, shape, *depth_mm, *cone_mm, *limit))]
    VBitConeExceeded {
        /// The operation.
        op: OperationId,
        /// The region's outline.
        shape: Box<ShapeRef>,
        /// The flank engagement, mm.
        depth_mm: f64,
        /// The cutting height, mm: a V-bit's cone height, `diameter / (2
        /// tan(α/2))`, or a tapered ball nose's `min(flute_length_mm,
        /// h_R)`.
        cone_mm: f64,
        /// What sets `cone_mm`.
        limit: CuttingLimit,
    },
    /// A countersink Drill's tool is not a V-bit (format 21,
    /// `countersink_needs_v_bit`): its depth follows the bit's angle.
    /// Validation reports this first.
    #[error(
        "operation `{op}` countersinks with tool `{tool}`, {cutter}; a countersink needs a V-bit, whose angle sets the depth"
    )]
    CountersinkNeedsVBit {
        /// The operation.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The cutter in words, such as `a drill`.
        cutter: &'static str,
    },
    /// A countersink's mouth is not a positive number (format 21,
    /// `countersink_diameter_positive`). Validation reports this first.
    #[error("operation `{op}` has a countersink diameter_mm of {diameter_mm}; it must be above 0")]
    CountersinkDiameterPositive {
        /// The operation.
        op: OperationId,
        /// The mouth's diameter as set, mm.
        diameter_mm: f64,
    },
    /// A countersink's mouth is wider than its V-bit (format 21,
    /// `countersink_mouth_exceeds_tool`): past its diameter the bit has
    /// no cutting edge. Validation reports this first.
    #[error(
        "operation `{op}` asks for a {mouth_mm} mm countersink, wider than its {tool_mm} mm V-bit"
    )]
    CountersinkMouthExceedsTool {
        /// The operation.
        op: OperationId,
        /// The mouth's diameter, mm.
        mouth_mm: f64,
        /// The tool's diameter, mm.
        tool_mm: f64,
    },
    /// A countersink would engage its V-bit's flanks deeper than the
    /// cone is tall, so the shank would cut (format 21,
    /// `v_bit_cone_exceeded`): its depth plus, unless
    /// an enabled earlier Pocket at the start depth holds the bit, the
    /// start depth. Validation reports this first.
    #[error(
        "operation `{op}` countersinks with its V-bit's flanks engaged {engaged_mm:.3} mm deep, but the bit's cone is only {cone_mm:.3} mm tall, so its shank would cut; clear the start depth with a Pocket first, or use a smaller mouth or a wider V-bit"
    )]
    CountersinkConeExceeded {
        /// The operation.
        op: OperationId,
        /// The flank engagement, mm.
        engaged_mm: f64,
        /// The cone height, `diameter / (2 tan(α/2))`, mm.
        cone_mm: f64,
    },
    /// A V-Carve's `start_depth_mm` is not a number from 0 to the stock
    /// thickness.
    #[error(
        "operation `{op}` has start_depth_mm {start_depth_mm}; it must be from 0 to the stock thickness"
    )]
    InvalidStartDepth {
        /// The operation.
        op: OperationId,
        /// The start depth given, mm.
        start_depth_mm: f64,
    },
    /// A V-Carve, a countersink or a Photo V-Carve starts below the stock
    /// top, no enabled earlier Pocket holds its footprint, and the
    /// operation does not say another
    /// program cleared it (`start_depth_uncleared`).
    /// Validation reports this first.
    #[error(
        "operation `{op}` starts {start_depth_mm} mm below the stock top, but no earlier Pocket clears that; add one, or set start_plane_cleared_externally if another program cuts it"
    )]
    StartDepthUncleared {
        /// The operation.
        op: OperationId,
        /// The start depth, mm.
        start_depth_mm: f64,
    },
    /// A carve's clearing pass cannot run (format 20, capability 40; the
    /// validation rules `clearing_needs_flat_depth`,
    /// `clearing_needs_end_mill` and `clearing_dangling_tool`, re-checked).
    /// Validation reports these first.
    #[error("operation `{op}` has a clearing pass with tool `{tool}` that cannot run: {reason}")]
    ClearingInvalid {
        /// The carve.
        op: OperationId,
        /// The pass's tool.
        tool: ToolId,
        /// Why.
        reason: ClearingProblem,
    },
    /// A V-bit's cone along the generated toolpath crosses a wall of its
    /// carved region, its tip leaves the region, or it cuts sideways above
    /// the start plane (generator-side S17, `docs/specs/phase-3/design.md`,
    /// "V-Carve generator", step 10). A defect in the generator, never in
    /// the user's project: the toolpath is not returned.
    #[error(
        "operation `{op}` would cut {overlap_mm:.4} mm past a wall of {shape} at ({x_mm:.3}, {y_mm:.3}, {z_mm:.3}) mm; no toolpath was produced"
    )]
    ConeOffMaterial {
        /// The operation.
        op: OperationId,
        /// The region the point is in or nearest.
        shape: Box<ShapeRef>,
        /// Where, mm, project space.
        x_mm: f64,
        /// Where, mm.
        y_mm: f64,
        /// Where, mm.
        z_mm: f64,
        /// How far past the wall, mm: always more than the flatten
        /// tolerance the test allows, so the message shows it.
        overlap_mm: f64,
    },
    /// A V-bit toolpath holds an arc move, which the generator-side cone
    /// test (step 10) is not written for: a V toolpath is straight moves.
    /// A defect in the generator, never in the user's project: the
    /// toolpath is not returned (it was `ConeOffMaterial` at 0 mm).
    #[error(
        "operation `{op}` has an arc move ending at ({x_mm:.3}, {y_mm:.3}, {z_mm:.3}) mm in {shape}, which its V-bit cone test does not take; no toolpath was produced"
    )]
    ConeArcMove {
        /// The operation.
        op: OperationId,
        /// The region the arc ends in or nearest.
        shape: Box<ShapeRef>,
        /// Where the arc ends, mm, project space.
        x_mm: f64,
        /// Where, mm.
        y_mm: f64,
        /// Where, mm.
        z_mm: f64,
    },
    /// A male Inlay's drawn boundary has a problem (format 26;
    /// validation's `inlay_boundary_*`), found again by the generator as
    /// every generator re-checks validation. Validation reports this first.
    #[error("operation `{op}`'s drawn boundary cannot be used: {problem:?}")]
    InlayBoundary {
        /// The Inlay.
        op: OperationId,
        /// What is wrong with it.
        problem: dc_project::BoundaryProblem,
    },
    /// One of an Inlay's values is unset (format 22, capability 45;
    /// validation's `operation_value_unset`): `depth_mm`, `glue_gap_mm` or
    /// `plug_depth_mm` on either side, `margin_mm` on a male. Validation
    /// reports this first.
    #[error("operation `{op}` has no {field}; export fails until it is set")]
    InlayValueUnset {
        /// The Inlay.
        op: OperationId,
        /// The field, as the project file names it.
        field: &'static str,
    },
    /// An Inlay's `depth_mm` or `plug_depth_mm` is not a number above 0
    /// (format 22; validation's `out_of_range`). Validation reports this
    /// first.
    #[error("operation `{op}` has {field} {value_mm} mm; it must be above 0")]
    InlayValueRange {
        /// The Inlay.
        op: OperationId,
        /// The field, as the project file names it.
        field: &'static str,
        /// The value given, mm.
        value_mm: f64,
    },
    /// An Inlay's glue gap is not 0 or more and below its depth (format
    /// 22, `inlay_glue_gap_not_below_depth`): the male starts `depth_mm −
    /// glue_gap_mm` below the stock top, so its plug would have no wall.
    /// Validation reports this first.
    #[error(
        "operation `{op}` has glue_gap_mm {glue_gap_mm} mm; it must be 0 or more and below its depth_mm {depth_mm} mm, or the plug has no wall to seat"
    )]
    InlayGlueGap {
        /// The Inlay.
        op: OperationId,
        /// The glue gap given, mm.
        glue_gap_mm: f64,
        /// The depth, mm.
        depth_mm: f64,
    },
    /// A male Inlay's margin is not a number above 0 (format 22,
    /// `inlay_margin_positive`). Validation reports this first.
    #[error(
        "operation `{op}` is a male inlay with margin_mm {margin_mm} mm; its surround is carved that far beyond the design, so it must be above 0"
    )]
    InlayMargin {
        /// The Inlay.
        op: OperationId,
        /// The margin given, mm.
        margin_mm: f64,
    },
    /// A male Inlay's cut-out tool is wider than the band's flat floor
    /// ring (format 23), `margin_mm − 2·plug_depth_mm·tan(α/2)`
    /// wide, so the cut-out would cut a wall.
    #[error(
        "operation `{op}` cuts its plug out with a {diameter_mm} mm end mill in a flat floor {floor_mm:.3} mm wide; raise margin_mm to at least {needed_mm:.3} mm"
    )]
    InlayCutOutNoRoom {
        /// The Inlay.
        op: OperationId,
        /// The cut-out tool's diameter, mm.
        diameter_mm: f64,
        /// The floor ring's width, mm.
        floor_mm: f64,
        /// The least margin with room, mm.
        needed_mm: f64,
    },
    /// An Inlay cut with a tapered ball nose has a part or a gap too narrow
    /// for the bit (`inlay_too_narrow_for_bit`): rounding
    /// the design for the bit ([`dc_project::rounded_for_bit`]) would
    /// remove, split or join a part or a hole, which is not rounding. A
    /// part needs `2 R_min`, `2 ((D − G)·tan β + w_t)`, and a gap `2 w_t`.
    #[error(
        "operation `{op}` has a {what} {width_mm:.3} mm wide at ({x_mm:.3}, {y_mm:.3}), but its tapered ball nose needs {needed_mm:.3} mm there to carve both boards so the plug seats; {fix}",
        what = match kind {
            dc_project::CornerKind::Point => "part",
            dc_project::CornerKind::Notch => "gap",
        },
        fix = match kind {
            dc_project::CornerKind::Point => "widen it, lower depth_mm − glue_gap_mm, or use a bit with a finer tip",
            dc_project::CornerKind::Notch => "widen the gap, join the parts in the drawing, or use a bit with a finer tip",
        }
    )]
    InlayTooNarrowForBit {
        /// The Inlay.
        op: OperationId,
        /// A part (`Point`) or a gap (`Notch`).
        kind: dc_project::CornerKind,
        /// Where, mm, project space, as drawn (the male's mirrored back).
        x_mm: f64,
        /// See `x_mm`.
        y_mm: f64,
        /// How wide it is, mm: twice the largest clearance of the piece the
        /// rounding would lose.
        width_mm: f64,
        /// How wide it must be, mm.
        needed_mm: f64,
    },
    /// A male Inlay's band runs past a stock edge, which clips it,
    /// but its design is too near that edge for what the band holds there:
    /// the V-bit along the plug's foot with its full radius on the board,
    /// the edge pass's floor ring and the V-bit's flank with an open edge,
    /// and the cut-out's floor ring ([`dc_project::MaleBand::board_room_mm`]).
    /// The design's own cut is never clipped.
    #[error(
        "operation `{op}`'s male design is {distance_mm:.3} mm from the stock's {edge} edge, which clips its band, but the band needs {needed:.3} mm there (the V-bit along the plug's foot with its whole radius on the board, and the end mills' floor ring); move the design at least {shift:.3} mm away from that edge, or make the stock at least {stock:.3} mm {across} with the design centered",
        needed = up_mm(*needed_mm),
        shift = up_mm(needed_mm - distance_mm),
        stock = up_mm(*stock_mm),
        across = if edge.is_x() { "wide" } else { "long" }
    )]
    InlayTooNearEdge {
        /// The Inlay.
        op: OperationId,
        /// The edge.
        edge: StockEdge,
        /// How far the design is from it, mm.
        distance_mm: f64,
        /// The least distance that fits, mm.
        needed_mm: f64,
        /// The stock's least width (an X edge) or length (a Y edge) that
        /// fits the design centred, mm.
        stock_mm: f64,
    },
    /// A Photo V-Carve names a bitmap the project does not hold
    /// (format 27, `photo_unknown_bitmap`). Validation reports this first.
    #[error("operation `{op}` carves bitmap `{bitmap}`, which is not in the project")]
    PhotoBitmapUnknown {
        /// The Photo V-Carve.
        op: OperationId,
        /// The missing bitmap's id.
        bitmap: BitmapId,
    },
    /// A Photo V-Carve's setting cannot be cut (format 27): unset, out of
    /// its range (validation's `photo_*` rules, re-checked), or so fine
    /// that its grooves would pass [`crate::photo::MAX_PHOTO_MOVES`].
    #[error("{}", photo_setting(op, field, *value, problem))]
    PhotoSetting {
        /// The Photo V-Carve.
        op: OperationId,
        /// The field at fault: `max_depth_mm`, `line_angle_deg`,
        /// `line_spacing_fraction`, `sample_mm` or `stepover_retract_mm`.
        field: &'static str,
        /// Its value; `None` when it is unset.
        value: Option<f64>,
        /// What is wrong with it.
        problem: PhotoProblem,
    },
    /// A bitmap's stored picture cannot be decoded (format 27): its data
    /// is corrupt or cut short behind a good header, which only decoding
    /// finds (`dc_project::Bitmap::pixels`).
    #[error("bitmap `{bitmap}` cannot be read: {reason}")]
    BitmapDecode {
        /// The bitmap.
        bitmap: BitmapId,
        /// Why.
        reason: BitmapError,
    },
    /// A surface operation's tool is not one a surface is cut with
    /// (phase 7): a drill, an engraving bit, or a tapered ball nose
    /// whose shape is not fully set. Its shape is what decides how deep
    /// it may go, so it is never guessed.
    #[error("{}", surface_cutter_message(tool, cutter, *problem))]
    SurfaceCutter {
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique.
        tool_id: ToolId,
        /// The cutter in words, such as `a drill`.
        cutter: &'static str,
        /// What is wrong with it.
        problem: SurfaceCutterProblem,
    },
    /// A Surface Rough's tool is neither an end mill nor a ball nose:
    /// it clears each level as a Pocket does, with a flat cutter's
    /// footprint, which a ball nose is inside and a V-bit or a tapered
    /// ball nose is not a fair picture of.
    #[error(
        "operation `{op}` roughs with tool `{tool}`, {cutter}; a Surface Rough needs an end mill or a ball nose"
    )]
    SurfaceRoughCutter {
        /// The operation.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The cutter in words.
        cutter: &'static str,
    },
    /// A surface operation names no model (`surface_no_targets`).
    /// Validation reports this first.
    #[error("operation `{op}` names no model to cut")]
    SurfaceNoTargets {
        /// The operation.
        op: OperationId,
    },
    /// A surface operation's target cannot be cut as a model
    /// (`surface_target_not_model`, `model_unknown`,
    /// `model_without_heights`, `model_unreadable`). Validation reports
    /// each first.
    #[error("operation `{op}` targets instance `{instance}`, {problem}")]
    SurfaceTarget {
        /// The operation.
        op: OperationId,
        /// The target.
        instance: InstanceId,
        /// What is wrong with it.
        problem: SurfaceTargetProblem,
    },
    /// A surface operation's leave is negative or not a number. A
    /// negative leave would cut into the model.
    #[error("operation `{op}` has {field} {leave_mm}; it must be 0 or more")]
    SurfaceLeave {
        /// The operation.
        op: OperationId,
        /// The field: `leave_radial_mm`, `leave_axial_mm` or `leave_mm`.
        field: &'static str,
        /// The value given, mm.
        leave_mm: f64,
    },
    /// A surface operation's boundary leaves the cutter nowhere to go
    /// (phase 7 functional spec, capability 148): the shapes to cut
    /// within are narrower than the tool, or the shapes and models to
    /// keep out of cover everything.
    #[error(
        "operation `{op}` has nowhere to cut: its boundary, less what it keeps out of, leaves no room for its tool; widen the boundary or use a smaller tool"
    )]
    SurfaceEmptyBoundary {
        /// The operation.
        op: OperationId,
    },
    /// A model's section at one level has more corners than can be
    /// worked with (capability 148): the mesh is too finely divided to
    /// cut at that level, or a heightmap's outline is after it was made
    /// as coarse or as thin as it may be. Upstream's
    /// `surface3dMeshTooDense`.
    #[error(
        "operation `{op}` cannot cut at Z {z_mm:.3} mm: its model's outline there has {vertices} corners, over the limit of {budget}; {model}"
    )]
    SurfaceTooDense {
        /// The operation.
        op: OperationId,
        /// The level, mm above the stock bottom.
        z_mm: f64,
        /// How many corners the level's outlines have.
        vertices: usize,
        /// The most allowed.
        budget: usize,
        /// The kind of model with the most of those corners.
        model: DenseModel,
    },
    /// A Surface Rough would cut at more levels than one operation may
    /// have: its step-down is tiny for the depth, or its model has that
    /// many flats at heights of their own, each of which asks for a
    /// level. Refused, not cut short: a level left out is material the
    /// user expects gone.
    #[error(
        "operation `{op}` would cut at {levels} levels, over the limit of {limit}; use a larger step-down, or a model with fewer flat steps"
    )]
    SurfaceTooManyLevels {
        /// The operation.
        op: OperationId,
        /// How many levels it would have.
        levels: usize,
        /// The most allowed.
        limit: usize,
    },
    /// A Surface Rough leaves more above its model than the model is
    /// high (`surface_leave_exceeds_model`). Validation reports this
    /// first.
    #[error(
        "operation `{op}` leaves {leave_mm} mm above instance `{instance}`, which is only {height_mm} mm high; leave less"
    )]
    SurfaceLeaveExceedsModel {
        /// The operation.
        op: OperationId,
        /// The target.
        instance: InstanceId,
        /// The leave, mm.
        leave_mm: f64,
        /// The model's height as placed, mm.
        height_mm: f64,
    },
    /// A Surface Finish asks for a cleanup after roughing its tool cannot
    /// cut (capability 146): the walls' pass takes an end mill or a ball
    /// nose, the floors' an end mill, whose flat bottom leaves a floor
    /// flat. A ball's floor pass leaves scallops, which the finish is
    /// for; a V-bit and a tapered ball nose stand off a wall by their
    /// shank's radius, not their tip's. Refused, never cut otherwise.
    #[error(
        "operation `{op}` cleans up after roughing ({passes}) with tool `{tool}`, {cutter}; the walls take an end mill or a ball nose, the floors an end mill: choose such a tool or clear the pass"
    )]
    SurfaceCleanupCutter {
        /// The operation.
        op: OperationId,
        /// The tool's name.
        tool: String,
        /// The tool's id.
        tool_id: ToolId,
        /// The cutter in words.
        cutter: &'static str,
        /// The passes it cannot cut, in words: `walls and floors` or
        /// `floors`.
        passes: &'static str,
    },
    /// A Surface Finish's scallop height is 0 or less, or not below the
    /// radius of its tool's ball (`surface_scallop_out_of_range`;
    /// upstream's `finishScallopHeightOutOfRange`). Validation reports
    /// this first.
    #[error(
        "operation `{op}` has scallop_height_mm {scallop_height_mm} mm; a scallop height is above 0{}",
        below_ball(*.ball_radius_mm)
    )]
    SurfaceScallopOutOfRange {
        /// The operation.
        op: OperationId,
        /// The value set, mm.
        scallop_height_mm: f64,
        /// The radius of the tool's ball, mm, when the height is not
        /// below it; `None` when the height is 0 or less.
        ball_radius_mm: Option<f64>,
    },
    /// A Surface Finish's slope range is not one (`surface_slope_invalid`;
    /// upstream's `finishSlopeInvalid`): an end is not a number from 0
    /// to 90, or the least is above the greatest. Validation reports
    /// this first. Nothing is cut: a range that cannot be read is never
    /// taken for no range.
    #[error(
        "operation `{op}` has slope_min_deg {} and slope_max_deg {}; a slope is from 0 (flat) to 90 degrees (vertical), the least no greater than the greatest",
        slope_end(*.slope_min_deg),
        slope_end(*.slope_max_deg)
    )]
    SurfaceSlopeInvalid {
        /// The operation.
        op: OperationId,
        /// `slope_min_deg` as set.
        slope_min_deg: Option<f64>,
        /// `slope_max_deg` as set.
        slope_max_deg: Option<f64>,
    },
    /// A Surface Finish's slope range picks out more separate patches of
    /// the surface than one operation may cut (upstream's
    /// `finishSlopeTooComplex`): a surface that crosses the range's ends
    /// again and again, as a rough or noisy one does. Refused, never cut
    /// short: a patch left out is surface left uncut.
    #[error(
        "operation `{op}` has a slope range that picks out more than {limit} separate patches of its surface; widen the range (slope_min_deg, slope_max_deg), smooth the model, or cut a smaller area with a boundary"
    )]
    SurfaceSlopeTooComplex {
        /// The operation.
        op: OperationId,
        /// The most patches allowed.
        limit: u64,
    },
    /// A Surface Finish's angle is not a number of degrees.
    #[error("operation `{op}` has angle {angle_deg}°; it must be a number of degrees")]
    SurfaceAngle {
        /// The operation.
        op: OperationId,
        /// The angle given, degrees.
        angle_deg: f64,
    },
    /// A Waterline Surface Finish's step-down, typed or worked out from
    /// its scallop height and least slope, is below the least a
    /// Waterline takes (`surface::waterline::MIN_WATERLINE_STEP_DOWN_MM`).
    #[error(
        "operation `{op}` is a Waterline with step-down {step_down_mm:.4} mm, below the least of {min_mm} mm; raise the step-down, the scallop height or Slope from"
    )]
    SurfaceStepDownTooSmall {
        /// The operation.
        op: OperationId,
        /// The step-down it would have, mm.
        step_down_mm: f64,
        /// The least a Waterline takes, mm.
        min_mm: f64,
    },
    /// A Waterline Surface Finish is set to cut both ways (capability
    /// 144): a ring round a model is cut one way, Conventional or Climb,
    /// and only a Parallel finish's passes can alternate.
    #[error(
        "operation `{op}` is a Waterline set to cut both ways, which only a Parallel finish can: its rings are cut one way round the model; set direction to conventional or climb"
    )]
    SurfaceRingDirection {
        /// The operation.
        op: OperationId,
    },
    /// A Constant scallop Surface Finish is set to cut both ways
    /// (capability 144): each of its passes is a curve a spacing in from
    /// the one before, cut one way, Conventional or Climb, and only a
    /// Parallel finish's passes can alternate.
    #[error(
        "operation `{op}` is a Constant scallop set to cut both ways, which only a Parallel finish can: each pass is cut one way along the surface; set direction to conventional or climb"
    )]
    SurfaceScallopDirection {
        /// The operation.
        op: OperationId,
    },
    /// A Constant scallop Surface Finish's spacing is finer than its
    /// surface is sampled (capability 148; upstream's
    /// `constantScallopResolutionTooCoarse`): its passes are curves of a
    /// field with a value at each cell of the grid, and a cell wider
    /// than the spacing cannot place one. Refused before any work, never
    /// cut coarsely.
    #[error(
        "operation `{op}` spaces its passes {spacing_mm:.4} mm apart, finer than its surface can be sampled, in cells of {cell_mm:.4} mm: a constant scallop's passes cannot be placed closer than a cell; raise the scallop height or the stepover, or cut a smaller area with a boundary"
    )]
    ScallopSpacingTooFine {
        /// The operation.
        op: OperationId,
        /// The spacing asked for, mm.
        spacing_mm: f64,
        /// The cell the surface is sampled at, mm.
        cell_mm: f64,
    },
    /// A Surface Finish would take more work than one operation may:
    /// its passes are too close for the area it cuts, or its tool too
    /// large for how finely the surface is sampled. Refused before the
    /// work is done, and never cut short: a pass left out is material
    /// left standing.
    #[error(
        "operation `{op}` would need {count} {what}, over the limit of {limit}; space its passes wider (a larger stepover or scallop height), cut a smaller area with a boundary, or use a smaller tool"
    )]
    SurfaceTooFine {
        /// The operation.
        op: OperationId,
        /// What there would be too many of: `passes`, `toolpath points`
        /// or `surface samples`.
        what: &'static str,
        /// How many it would need, at least.
        count: u64,
        /// The most allowed.
        limit: u64,
    },
    /// The containment pairs given to the sequencer form a cycle, so no
    /// shape can be cut first. `nest` never produces one.
    #[error("shape {shape} encloses itself through other shapes; no cut order exists")]
    ContainmentCycle {
        /// A shape on the cycle.
        shape: ShapeRef,
    },
    /// Any other geometry failure.
    #[error(transparent)]
    Geometry(GeometryError),
}

/// A geometry failure as it is, but for a defect the geometry code found
/// in itself ([`GeometryError::Internal`]): that is this crate's
/// [`CamError::Internal`], for a generator to name its operation in
/// (`CamError::for_op`).
impl From<GeometryError> for CamError {
    fn from(error: GeometryError) -> Self {
        match error {
            GeometryError::Internal { what } => Self::internal(what),
            other => Self::Geometry(other),
        }
    }
}

impl CamError {
    /// [`CamError::Internal`] for the invariant `what`, with no operation
    /// named yet: the generator names it on the way out
    /// ([`CamError::for_op`]).
    pub(crate) fn internal(what: &'static str) -> Self {
        Self::Internal { op: None, what }
    }

    /// This error with `op` named, when it is a [`CamError::Internal`]
    /// that names none; any other error as it is.
    #[must_use]
    pub(crate) fn for_op(self, op: &OperationId) -> Self {
        match self {
            Self::Internal { op: None, what } => Self::Internal {
                op: Some(op.clone()),
                what,
            },
            other => other,
        }
    }

    /// The shape this error is about, when it is about one that cannot
    /// be cut as drawn.
    #[must_use]
    pub const fn shape(&self) -> Option<&ShapeRef> {
        match self {
            Self::InvalidTarget { shape, .. } => Some(shape),
            _ => None,
        }
    }

    /// Where on the stock, project millimetres, the error is: the point
    /// where a target's outline crosses itself. What the app marks on the
    /// Viewport and frames when the error's row is clicked.
    #[must_use]
    pub const fn point(&self) -> Option<dc_geometry::Point> {
        match self {
            Self::InvalidTarget {
                source: dc_geometry::GeometryError::SelfIntersecting { at },
                ..
            } => Some(*at),
            _ => None,
        }
    }
}

/// `items[index]`, for a lookup the caller's own construction makes sure
/// of; [`CamError::Internal`] naming `what` when it is missing, where
/// indexing would panic and `get` with a fallback would cut something
/// else.
pub(crate) fn at<'a, T>(
    items: &'a [T],
    index: usize,
    what: &'static str,
) -> Result<&'a T, CamError> {
    items.get(index).ok_or_else(|| CamError::internal(what))
}

/// [`at`], mutably.
pub(crate) fn at_mut<'a, T>(
    items: &'a mut [T],
    index: usize,
    what: &'static str,
) -> Result<&'a mut T, CamError> {
    items.get_mut(index).ok_or_else(|| CamError::internal(what))
}

/// [`CamError::Internal`]'s text.
fn internal_message(op: Option<&OperationId>, what: &str) -> String {
    let subject = op.map_or_else(|| "a toolpath".to_owned(), |op| format!("operation `{op}`"));
    format!(
        "{subject} could not be generated because of a defect in DreamCarve, not in the project: {what}; no toolpath was produced; please report this as a bug"
    )
}

/// `mm` rounded up to the thousandth a message shows, so a length the
/// user must reach is never shown short of it; a value a hair
/// above a thousandth stays on it.
fn up_mm(mm: f64) -> f64 {
    (mm * 1000.0 - ON_THOUSANDTH).ceil() / 1000.0
}

/// How far above a thousandth of a millimetre, in thousandths, a length
/// may be and still be shown as that thousandth ([`up_mm`]): the noise of
/// the arithmetic that made it.
const ON_THOUSANDTH: f64 = 1e-6;

/// The words [`CamError::EndSegmentHasNoRoom`] adds for a last pass
/// stock to leave: none without one.
fn with_stock_to_leave(stock_to_leave_mm: Option<f64>) -> String {
    stock_to_leave_mm.map_or_else(String::new, |a| {
        format!(" and its {a} mm last pass stock to leave")
    })
}

/// [`CamError::VBitConeExceeded`]'s text: a V-bit's as before, its cone
/// named; a tapered ball nose's naming its flutes or where its cone
/// reaches its cutting diameter.
fn cone_exceeded_message(
    op: &OperationId,
    shape: &ShapeRef,
    depth_mm: f64,
    cone_mm: f64,
    limit: CuttingLimit,
) -> String {
    match limit {
        CuttingLimit::Cone => format!(
            "operation `{op}` carves {shape} with its V-bit's flanks engaged {depth_mm:.3} mm deep, but the bit's cone is only {cone_mm:.3} mm tall, so its shank would cut; set a flat depth, use a wider V-bit, or clear the start depth with a Pocket first"
        ),
        CuttingLimit::Flutes => format!(
            "operation `{op}` carves {shape} with its tapered ball nose's flanks engaged {depth_mm:.3} mm deep, past the bit's {cone_mm:.3} mm flutes, so its shank would rub; set a flat depth, use a wider bit, or clear the start depth with a Pocket first"
        ),
        CuttingLimit::CuttingDiameter { diameter_mm } => format!(
            "operation `{op}` carves {shape} with its tapered ball nose's flanks engaged {depth_mm:.3} mm deep, past {cone_mm:.3} mm, where it reaches its {diameter_mm:.3} mm cutting diameter and stops being a taper; set a flat depth, use a wider bit, or clear the start depth with a Pocket first"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The internal-defect error tells the user it is DreamCarve's bug to
    /// report, and names the operation and the invariant (code review
    /// finding 1.2).
    #[test]
    fn internal_defect_names_the_operation_and_the_invariant() {
        let err = CamError::internal("a pass has no path").for_op(&OperationId::new("cut-out"));
        assert_eq!(
            err.to_string(),
            "operation `cut-out` could not be generated because of a defect in DreamCarve, not in the project: a pass has no path; no toolpath was produced; please report this as a bug"
        );
    }

    /// The sequencer is not told the operation, so its defects read
    /// without one until a generator names it.
    #[test]
    fn internal_defect_without_an_operation_still_reads() {
        assert_eq!(
            CamError::internal("a unit has no block").to_string(),
            "a toolpath could not be generated because of a defect in DreamCarve, not in the project: a unit has no block; no toolpath was produced; please report this as a bug"
        );
    }

    /// `for_op` names the operation once: an error that already names
    /// one, and any other error, pass through.
    #[test]
    fn for_op_leaves_other_errors_and_a_named_defect_alone() {
        let named = CamError::internal("x").for_op(&OperationId::new("first"));
        assert_eq!(named.clone().for_op(&OperationId::new("second")), named);
        assert_eq!(
            CamError::MissingThickness.for_op(&OperationId::new("op")),
            CamError::MissingThickness
        );
    }

    /// A lookup that cannot miss returns the item, and the defect when it
    /// does miss, never a default.
    #[test]
    fn at_is_the_item_or_the_internal_defect() {
        let mut items = [1, 2];
        assert_eq!(at(&items, 1, "an item"), Ok(&2));
        assert_eq!(at(&items, 2, "an item"), Err(CamError::internal("an item")));
        assert_eq!(
            at_mut(&mut items, 2, "an item"),
            Err(CamError::internal("an item"))
        );
        if let Ok(slot) = at_mut(&mut items, 0, "an item") {
            *slot = 5;
        }
        assert_eq!(items, [5, 2]);
    }

    /// A defect the geometry code finds in itself is this crate's
    /// internal defect, which a generator names its operation in; any
    /// other geometry failure stays what it is.
    #[test]
    fn a_geometry_defect_is_an_internal_defect() {
        let defect = CamError::from(GeometryError::Internal { what: "a hole" });
        assert_eq!(defect, CamError::internal("a hole"));
        assert_eq!(
            defect.for_op(&OperationId::new("carve")),
            CamError::Internal {
                op: Some(OperationId::new("carve")),
                what: "a hole",
            }
        );
        assert_eq!(
            CamError::from(GeometryError::Unresolved),
            CamError::Geometry(GeometryError::Unresolved)
        );
    }
}
