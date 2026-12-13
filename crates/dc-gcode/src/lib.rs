// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Post-processor model and G-code emission for DreamCarve. Phase 1 adds
//! grblHAL and GRBL; phase 2 LinuxCNC, Mach3, UCCNC and generic RS274/NGC.
//!
//! The [`PostProcessor`] type and the bundled definitions live in
//! `dc-project`, which loads a project's reference to one (#106); this crate
//! emits G-code with the effective definition. [`emit`](fn@emit) writes a program
//! from toolpaths, then parses it back and checks the safety rules on the
//! text (`docs/specs/phase-1/design.md`, "Emission").

pub(crate) mod arcfit;
mod ascii;
pub(crate) mod canned;
pub(crate) mod emit;
mod error;
pub mod estimate;
pub mod format;
mod material;
pub mod parse;
#[cfg(test)]
mod post;
mod safety;
pub mod transform;

pub use dc_project::PostProcessor;
pub use emit::{
    CannedExpansion, EmitOp, ExportWarning, FirstTool, Pause, Program, ProgramSplit, Setup,
    StopNote, emit, emit_programs, machine_lift_limits_note, scaling_note, stop_before, stop_parts,
    written_by_setup, written_runs,
};
pub use error::ExportError;
pub use estimate::{Estimate, estimate, estimate_moves};
pub use parse::{CycleModel, MachineMove, parse_motion, parse_motion_with};
pub use safety::{AxisRange, Extents, MAX_LINE_CHARS};
