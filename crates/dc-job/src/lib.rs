// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The job pipeline both DreamCarve shells drive (`docs/specs/phase-4/design.md`,
//! "Overview" and "Data model → dc-job"): from a project to its programs,
//! with every error and warning found on the way; the toolpath preview;
//! the export summary's lines; a new project from a drawing; a drawing
//! imported into a project; the artwork checks of a drawing and of a
//! project's shapes; placed tabs. Moved down from the `dreamcarve`
//! CLI so the app calls the same functions and gets the same bytes, since
//! it has no other way to get them (functional spec, S20): the app's
//! crates depend on `dc-cam` and `dc-gcode` only through this crate, whose
//! re-exports below are the types a shell needs.
//!
//! Pure, as every `dc-*` crate: no file, terminal, clock or network I/O,
//! no panics. Problems that leave the result usable are [`Findings`];
//! those that do not are [`JobError`]. A shell reads the files, picks the
//! date, writes the programs and prints.

pub mod build;
pub mod carved;
pub mod checks;
mod error;
pub mod import;
pub mod lifting;
pub mod model;
pub mod names;
pub mod picture;
pub mod prep_report;
pub mod preview;
pub mod project_from;
pub mod reach;
pub mod report;
pub mod setup_sheet;
pub mod sides;
pub mod simulate;
pub mod summary;
pub mod tabs;
pub mod twins;

pub use build::{
    Built, FINISH_OUTSIDE_ROUGH_CODE, Finding, Findings, FinishOutsideRough, Finished,
    GLUE_UP_NOTHING_AFTER_CODE, Generated, ProgramSummary, REACH_TOLERANCE_MM, RunSummary, Tier,
    build, build_board, build_setup, finish, finish_outside_rough, generate_operation,
    project_checks, scallop_spacing_mm, scallop_step_down_mm, summarize, validation,
};
pub use carved::{MaleFacts, SurfaceFacts, surface_facts};
pub use checks::Check;
pub use error::JobError;
pub use import::{Drawing, drawing_into};
pub use names::{program_names, program_suffixes};
pub use summary::{
    CarveFacts, EstimateConfig, Estimates, ProjectExtents, carve_facts, describe_carves,
    describe_operations, project_extents,
};

/// The simulation (`dc-sim`, phase 6), under the name the app's crates
/// reach it by: they list `dc-job` and not it, as for the engine's other
/// crates.
pub use dc_sim as sim;

// The `dc-cam` and `dc-gcode` types a shell needs, so the app's crates
// list neither (functional spec, S20).
pub use dc_cam::{
    CamError, Move, MoveKind, RunLabel, ShapeRef, ToolRun, Toolpath, Warning, WarningCode,
};
pub use dc_gcode::{
    AxisRange, EmitOp, Estimate, ExportError, ExportWarning, Extents, Program, ProgramSplit, Setup,
    StopNote,
};
