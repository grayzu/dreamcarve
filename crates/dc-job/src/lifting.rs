// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The cost of lifting between passes
//! (`docs/specs/phase-7/both-ways-and-carved-inlay.md`, capability 202;
//! design addendum, "The lifting hint"): how long an operation's lifts
//! take, out of its whole time, worked out from its toolpath with the
//! export estimator's arithmetic (`dc_gcode::estimate_moves`) and the
//! user's `[estimate]` settings, so it agrees with Program Details.
//! Nothing is generated again: the toolpath is the one the operation
//! already has.

use dc_cam::Toolpath;
use dc_gcode::Estimate;
use dc_project::Operation;

use crate::summary::{EstimateConfig, estimated_s};

/// An operation's lifts and its whole time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiftTime {
    /// The lift moves, timed: each retract, travel at safe Z, rapid
    /// down and descent at the plunge rate to a pass.
    pub lifting: Estimate,
    /// Every move, timed.
    pub total: Estimate,
    /// How many lifts there are.
    pub lifts: usize,
}

impl LiftTime {
    /// The lifts' time with `settings`, s.
    #[must_use]
    pub fn lifting_s(&self, settings: &EstimateConfig) -> f64 {
        estimated_s(&self.lifting, settings)
    }

    /// The whole time with `settings`, s.
    #[must_use]
    pub fn total_s(&self, settings: &EstimateConfig) -> f64 {
        estimated_s(&self.total, settings)
    }
}

/// The lifts of `toolpath` and its whole time; `None` until built.
#[must_use]
pub fn lift_time(toolpath: &Toolpath) -> Option<LiftTime> {
    let _ = toolpath;
    None
}

/// The lifting hint of `op` cut by `runs`' toolpaths (capability 202):
/// shown on a Parallel Surface Finish set to Conventional or Climb when
/// lifting takes at least a tenth of its time and at least a minute;
/// `None` otherwise, and until built.
#[must_use]
pub fn lifting_hint(
    op: &Operation,
    toolpaths: &[&Toolpath],
    settings: &EstimateConfig,
) -> Option<LiftTime> {
    let _ = (op, toolpaths, settings);
    None
}

#[cfg(test)]
mod tests;
