// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tool runs (`docs/specs/phase-3/design.md`, "Data model → dc-cam"): the
//! toolpaths of one operation, one per tool. A carve with clearing passes
//! cuts with an end mill per pass before its V-bit (#406); every other
//! operation, and a carve without them, is one run labelled
//! [`RunLabel::Main`]. An Inlay's runs are on two boards (#498): the
//! female's on the stock, the male's on its male board, each run tagged
//! with its [`Board`].

use crate::toolpath::Toolpath;
use dc_project::{Board, OperationId, ToolId};

/// One tool's toolpath of an operation, in its board's project space (mm,
/// Y-up; the male board's shares the stock's bottom-left corner and has
/// its own thickness).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolRun {
    /// Which run of the operation this is.
    pub label: RunLabel,
    /// The tool that cuts it.
    pub tool: ToolId,
    /// Its moves.
    pub toolpath: Toolpath,
    /// The board it cuts (#498): [`Board::Female`], the stock, for every
    /// operation's runs but an Inlay's male's.
    pub board: Board,
}

/// What a [`ToolRun`] cuts for its operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunLabel {
    /// The operation's own cut, with the operation's tool.
    Main,
    /// A clearing pass of a carve, with that pass's end mill.
    Clearing(ToolId),
    /// A male Inlay's cut-out (format 23, #443), with its end mill: the
    /// operation's last run, after the V-bit's.
    CutOut(ToolId),
    /// The relief's own Surface Rough or Surface Finish, named by its
    /// operation, cut again by an Inlay on the model's surface: on the
    /// male board over the plug's face (carved-inlay addendum,
    /// capability 210).
    Surface(OperationId),
    /// The clean-up pass of a male Inlay on the model's surface, with
    /// its clearing pass's end mill: the clearing pass again, its floor
    /// lowered (capability 210).
    CleanUp(ToolId),
    /// The relief's own Surface Rough or Surface Finish, named by its
    /// operation, cut again on the stock after the glue-up of an Inlay
    /// on the model's surface, over the plug's footprint: the flush-up
    /// (capability 211).
    FlushUp(OperationId),
    /// The glue-up of an Inlay on the model's surface (capabilities 211,
    /// 212): no tool run, but the stop between the stock's programs
    /// before it and after it, where the plug is glued in and sawn to
    /// the stock top. Only the simulation's plan holds it, as the place
    /// the plug's footprint is filled to the stock top.
    GlueUp,
}

impl RunLabel {
    /// How programs, summaries and the preview name the run of the
    /// operation called `name` (an id or a name): `name` itself for the
    /// operation's own run, `op2 (clearing t1)` for a clearing pass with
    /// tool `t1` (`docs/specs/phase-3/design.md`, "Clearing passes", step
    /// 4).
    #[must_use]
    pub fn naming(&self, name: &str) -> String {
        match self {
            Self::Main => name.to_owned(),
            Self::Clearing(tool) => format!("{name} (clearing {tool})"),
            Self::CutOut(tool) => format!("{name} (cut-out {tool})"),
            Self::Surface(op) => format!("{name} (plug face, {op})"),
            Self::CleanUp(tool) => format!("{name} (clean-up {tool})"),
            Self::FlushUp(op) => format!("{name} (flush-up, {op})"),
            Self::GlueUp => format!("{name} (glue-up)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clearing_run_is_named_after_its_tool() {
        assert_eq!(RunLabel::Main.naming("op2"), "op2");
        assert_eq!(
            RunLabel::Clearing(ToolId::new("t1")).naming("op2"),
            "op2 (clearing t1)"
        );
        assert_eq!(
            RunLabel::CutOut(ToolId::new("t2")).naming("op1"),
            "op1 (cut-out t2)"
        );
    }
}
