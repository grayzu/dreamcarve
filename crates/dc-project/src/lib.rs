// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Project data model and `.dcv` serialization for DreamCarve (ADR-0002).
//!
//! Defined by `docs/specs/phase-1/design.md`, "Data model → dc-project".
//! A [`Project`] is saved with [`save`] and read back with [`load`], which
//! migrates older files to [`CURRENT_VERSION`] and runs [`validate`](fn@validate).

mod bitmap;
mod contour;
mod countersink;
mod depth;
mod history;
mod ids;
mod inlay;
mod layout;
mod locate;
mod migrate;
mod model;
mod model_data;
mod post_processor;
mod project;
pub mod recorded;
mod serialize;
mod shape;
mod side;
mod tool;
pub mod twin;
pub mod units_input;
mod validate;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use bitmap::{BitmapColour, BitmapError, BitmapHeader, Grayscale, MAX_BITMAP_SIDE_PX};
pub use contour::{
    ContourDrawing, ContourModel, ContourPath, GroupBy, HeightRow, Levels, MAX_CONTOUR_LOOPS,
    MAX_CONTOUR_REGIONS, NO_LAYER_NAME, PathFillRule, RegionGroup, RestLevel, group_paths,
};
pub use countersink::{COUNTERSINK_TOLERANCE_MM, countersink_depth_mm};
pub use dc_geometry::shapes::gear::{GearCrest, GearFlanks, GearProblem, GearRoot};
pub use depth::{Depth, SHORT_OF_THROUGH_MM, Unresolved, opt_depth, resolve_depth_mm};
pub use history::{History, MAX_UNDO_STEPS};
pub use ids::{BitmapId, DefinitionId, GroupId, InstanceId, ModelId, OperationId, TabId, ToolId};
pub use inlay::{
    BandEdge, BandSource, BitRounding, BoundaryInstance, BoundaryProblem, CornerKind,
    DrawnBoundary, EdgePass, FACE_CELL_MM, GlueGapBelowBall, INLAY_MERGE_MM, MALE_HOLD_MM,
    MaleBand, NarrowestBand, PlugDepthBelowBall, RoundedDesign, RoundingChange,
    SEAT_TAPER_STEP_DEG, SEAT_TIP_STEP_MM, SeatSensitivity, SurfaceMale, TooNarrow, band_edge,
    band_edge_of, boundary_instance, boundary_regions, drawn_boundary, edge_pass,
    glue_gap_below_ball, inlay_profile, inlay_seat_sensitivity, male_band, plug_depth_below_ball,
    relief_finish, rounded_design, rounded_for_bit, seat_sensitivity, surface_male,
};
pub use locate::{PathSegment, SourceMap, TextPosition};
pub use migrate::{CURRENT_VERSION, MigrationNote, migrate, migrate_with_notes};
pub use model::{
    Bitmap, Board, BoreOp, Boundary, Cleanup, ClearanceStrategy, ClearingPass, CornerRelief,
    CutDirection, DepthPasses, DrillCycle, DrillOp, EngraveOp, Entry, FeatureDefinition,
    FeatureInstance, FinishDirection, FinishStrategy, Group, Heights, InlayCutOut, InlayOp,
    InlaySurface, LastPass, Lead, MODEL_TAB_THICKNESS_MM, MODEL_TAB_WIDTH_MM, MachineOrigin,
    MachiningOrder, MaleBoard, ModelTab, Operation, OriginXy, OriginZ, ParkXy, PathPoint,
    PeckRetract, PhotoStrategy, PhotoVCarveOp, PlacedTab, PocketOp, ProfileOp, Project,
    SHAPE_TAB_THICKNESS_MM, SHAPE_TAB_WIDTH_MM, STOP_NOTE_MAX_CHARS, Side, StartAt, Stock,
    StopAfter, SurfaceFinishOp, SurfaceOrder, SurfaceRoughOp, TabPlacement, TabShape, TabSpec,
    Tool, ToolKind, Units, VCarveOp, VCarveStrategy, WallPass, shape_tab_thickness_mm,
    through_cut_depth_mm,
};
pub use model_data::{
    HeightSamples, HeightmapModel, MAX_GAMMA, MAX_SMOOTHING_PX, MIN_GAMMA, MeshBuffers, MeshCounts,
    MeshData, MeshModel, MeshUnits, Model, ModelError, ModelShape, ModelSource, PictureData,
    UpAxis,
};
pub use post_processor::{
    ArcFormat, Axis, BundledDefinition, CannedCycles, Coolant, CoordinateSystem, DecimalPlaces,
    DwellUnits, FeedSpeed, FirstToolMode, MAX_FILE_EXTENSION_CHARS, Motion, NumberFormat,
    PostProcessor, PostProcessorError, PostProcessorRef, ProgramFormat, ResetReason, RetractMode,
    SettingReset, SpindleControl, SpindleDwell, Stop, ToolChange, ToolChangeMode, ToolNumbering,
    UnitCommands, WorkCoordinates, bundled_definition, bundled_definitions, is_m6_line,
    is_safe_file_extension, latest_definition, latest_definitions, own_tool_number,
    program_tool_numbers, switch_post,
};
pub use project::{ClearedPlane, cleared_start_plane};
pub use serialize::{LoadError, Loaded, SaveError, load, save};
pub use shape::{
    Align, Corner, FontRef, MAX_GEAR_TEETH, MAX_POLYGON_SIDES, MAX_PRESSURE_ANGLE_DEG,
    MIN_GEAR_TEETH, MIN_POLYGON_SIDES, MIN_PRESSURE_ANGLE_DEG, Measured, Shape,
};
pub use side::{Face, Flip, SideError, Sides, Turn};
pub use tool::{
    CuttingLimit, MAX_TAPER_ANGLE_DEG, TBN_FLUTES, TBN_TAPER, TBN_TIP, UnsetValue,
    tapered_tangent_height_mm,
};
pub use units_input::{LENGTH_DECIMALS, RATE_DECIMALS, round_length_mm, round_rate_mm_min};
pub use validate::{
    FinePasses, INLAY_MIN_PLUG_BASE_MM, MAX_FLATTEN_TOLERANCE_MM, MAX_RATE_MM_MIN, MAX_RPM,
    MAX_TOOL_DIAMETER_MM, MIN_BITMAP_OPACITY, MIN_PASS_SPACING_MM, NotOnModel, Problem, Severity,
    StartFootprint, TwinBreak, TwoSidedOnly, validate,
};
