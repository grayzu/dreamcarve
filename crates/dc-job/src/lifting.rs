// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The cost of lifting between passes
//! (`docs/specs/phase-7/both-ways-and-carved-inlay.md`, capability 202;
//! design addendum, "The lifting hint"): how long an operation's lifts
//! take, out of its whole time, worked out from its toolpath with the
//! export estimator's arithmetic ([`dc_gcode::estimate_moves`]) and the
//! user's `[estimate]` settings, so it agrees with Program Details.
//! Nothing is generated again: the toolpath is the one the operation
//! already has.

use dc_cam::{MoveKind, Toolpath};
use dc_gcode::{Estimate, estimate_moves};
use dc_geometry::EPS_MM;
use dc_project::{FinishDirection, FinishStrategy, Operation};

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

/// The lifts of `toolpath` and its whole time. A **lift** is a run of
/// moves that starts with a rapid and takes in every rapid after it and
/// the feed moves straight down (no movement in plan, Z falling) that
/// follow them: the retract, the travel at safe Z, the rapid down and
/// the descent at the plunge rate to a pass. A link that stays down is
/// cutting, not a lift. `None` for a toolpath with no move.
#[must_use]
pub fn lift_time(toolpath: &Toolpath) -> Option<LiftTime> {
    let first = toolpath.moves.first()?;
    // Each lift move with the move before it, so the estimator measures
    // it from where it starts.
    let mut lifting = Estimate::default();
    let mut lifts = 0;
    let mut in_lift = false;
    let mut previous = *first;
    for mv in &toolpath.moves {
        let straight_down = mv.is_cut()
            && matches!(mv.kind, MoveKind::Linear)
            && mv.to.xy().distance_to(previous.to.xy()) <= EPS_MM
            && mv.to.z < previous.to.z;
        let lifted = mv.is_rapid() || (in_lift && straight_down);
        if lifted {
            if !in_lift {
                lifts += 1;
            }
            lifting = lifting + estimate_moves(&[previous, *mv]);
        }
        in_lift = lifted;
        previous = *mv;
    }
    Some(LiftTime {
        lifting,
        total: estimate_moves(&toolpath.moves),
        lifts,
    })
}

/// The least share of an operation's time its lifts must take for the
/// hint to show (capability 202).
pub const HINT_LEAST_SHARE: f64 = 0.1;

/// The least time its lifts must take for the hint to show, s.
pub const HINT_LEAST_S: f64 = 60.0;

/// The lifting hint of `op` cut by `toolpaths` (capability 202): shown
/// on a Parallel Surface Finish set to Conventional or Climb when its
/// lifts take at least [`HINT_LEAST_SHARE`] of its time and at least
/// [`HINT_LEAST_S`]; `None` otherwise, and on *Both ways*, a Waterline
/// or a Constant scallop.
#[must_use]
pub fn lifting_hint(
    op: &Operation,
    toolpaths: &[&Toolpath],
    settings: &EstimateConfig,
) -> Option<LiftTime> {
    let Operation::SurfaceFinish(finish) = op else {
        return None;
    };
    if !matches!(finish.strategy, FinishStrategy::Parallel)
        || matches!(finish.direction, FinishDirection::BothWays)
    {
        return None;
    }
    let mut all: Option<LiftTime> = None;
    for toolpath in toolpaths {
        let Some(one) = lift_time(toolpath) else {
            continue;
        };
        all = Some(match all {
            Some(sum) => LiftTime {
                lifting: sum.lifting + one.lifting,
                total: sum.total + one.total,
                lifts: sum.lifts + one.lifts,
            },
            None => one,
        });
    }
    let all = all?;
    let (lifting_s, total_s) = (all.lifting_s(settings), all.total_s(settings));
    (lifting_s >= HINT_LEAST_S && lifting_s >= HINT_LEAST_SHARE * total_s).then_some(all)
}

#[cfg(test)]
mod tests;
