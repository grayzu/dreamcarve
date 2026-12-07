// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The sides of a two-sided project (`docs/specs/phase-7/two-sided.md`,
//! capabilities 155 and 169; `docs/specs/phase-7/two-sided-design.md`,
//! "Data model → dc-project (format 33)"): how many sides the stock is
//! cut from, how it is turned over, and which side an operation or a
//! Profile's tab belongs to.
//!
//! The half turn that takes project space to the bottom side's machine
//! space is [`Turn`], and the project as each side's machine sees it is
//! [`Project::on_side`](crate::Project::on_side), both in `side/turn.rs`:
//! the one mirror every reader of the bottom side goes through (S30).
//! Every reader of a side is given its view: the generators, the
//! emitter and the safety pass cut and check each side so
//! (`dc_job::build`, `dc_gcode::emit_programs`). A surface operation
//! that cuts round a model with tabs is still refused by name
//! (`dc_cam::CamError::ModelTabsNotBuilt`,
//! `dc_gcode::ExportError::ModelTabsNotBuilt`) until a model's tabs are
//! built into the surface.
//!
//! Each of these is absent from a file at its default, so a project with
//! one side saves what it saved before they existed (capability 169).

use serde::{Deserialize, Serialize};

mod turn;

pub use turn::{SideError, Turn};

/// A side of a two-sided project (CONTEXT.md: Side, Top Side, Bottom
/// Side). Named `Face` because `Side` is a Profile's: which side of an
/// outline the cutter runs on. Saved as `"top"` or `"bottom"`, and
/// absent from the file when `Top`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    /// The face that is up when the stock is first set up: the only side
    /// of a project with one side.
    #[default]
    Top,
    /// The face that is up once the stock is turned over.
    Bottom,
}

impl Face {
    /// The side as files and commands name it: `top` or `bottom`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }

    /// The other side.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }

    /// Whether this is the top side, which a file leaves out. Takes a
    /// reference because serde's `skip_serializing_if` calls it so.
    #[must_use]
    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if passes a reference"
    )]
    pub const fn is_top(&self) -> bool {
        matches!(self, Self::Top)
    }
}

/// How the stock is turned over between the sides (capability 155). Saved
/// as `"left_to_right"` or `"front_to_back"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flip {
    /// About the stock's centre line that runs front to back, parallel
    /// to Y: left and right change places.
    LeftToRight,
    /// About the stock's centre line that runs left to right, parallel
    /// to X: front and back change places.
    FrontToBack,
}

impl Flip {
    /// The flip in words, as a program's header and the messages say it:
    /// `left to right` or `front to back`.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::LeftToRight => "left to right",
            Self::FrontToBack => "front to back",
        }
    }
}

/// How many sides the stock is cut from (capability 155). Saved as
/// `"one"`, or `{ "two": { "flip": "left_to_right" } }`, and absent from
/// the file when `One`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Sides {
    /// One side, the top: every project before two-sided machining.
    #[default]
    One,
    /// Two sides, the stock turned over once between them.
    Two {
        /// How it is turned over.
        flip: Flip,
    },
}

impl Sides {
    /// Whether the stock is cut from one side, which a file leaves out.
    /// Takes a reference because serde's `skip_serializing_if` calls it
    /// so.
    #[must_use]
    #[allow(
        clippy::trivially_copy_pass_by_ref,
        reason = "serde's skip_serializing_if passes a reference"
    )]
    pub const fn is_one(&self) -> bool {
        matches!(self, Self::One)
    }

    /// Whether the stock is cut from both sides.
    #[must_use]
    pub const fn is_two(self) -> bool {
        matches!(self, Self::Two { .. })
    }

    /// How the stock is turned over; `None` with one side.
    #[must_use]
    pub const fn flip(self) -> Option<Flip> {
        match self {
            Self::One => None,
            Self::Two { flip } => Some(flip),
        }
    }
}

#[cfg(test)]
mod tests;
