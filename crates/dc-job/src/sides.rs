// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A side's work brought back to project space
//! (`docs/specs/phase-7/two-sided-design.md`, "Algorithms → The side
//! view and what the mirror changes", "Back to project space"). A bottom
//! side's toolpath is made in the bottom view
//! ([`dc_project::Project::on_side`]), the machine's own frame with the
//! stock turned over; [`to_project`] puts it where it is in the stock as
//! the project draws it, for the 3D view and for any check that compares
//! the two sides. The points go through [`dc_project::Turn`], the one
//! mirror (S30); nothing here writes a formula of its own.

use dc_cam::{Move, MoveKind, Toolpath};
use dc_project::Turn;

/// `toolpath`, made in one side's frame, as the other side's frame has
/// it: every end point at its [`Turn::point3`], every arc's centre at
/// its [`Turn::point`], and clockwise swapped with counter-clockwise,
/// since the turn is a mirror in plan and an arc that is clockwise seen
/// from above one face is counter-clockwise seen from above the other.
/// Feeds and dwells are kept. So a bottom side's toolpath comes out in
/// project space, with Z from the project's bed: what was cut going down
/// from the bottom face goes up from Z 0.
///
/// It is its own inverse, as the turn is: applied to a toolpath of
/// project space it gives the bottom side's.
#[must_use]
pub fn to_project(turn: &Turn, toolpath: &Toolpath) -> Toolpath {
    let turned = |centre: dc_geometry::Point| turn.point(centre);
    Toolpath {
        moves: toolpath
            .moves
            .iter()
            .map(|mv| Move {
                kind: match mv.kind {
                    MoveKind::ArcCw { centre } => MoveKind::ArcCcw {
                        centre: turned(centre),
                    },
                    MoveKind::ArcCcw { centre } => MoveKind::ArcCw {
                        centre: turned(centre),
                    },
                    kind @ (MoveKind::Rapid | MoveKind::Linear | MoveKind::Dwell { .. }) => kind,
                },
                to: turn.point3(mv.to),
                feed_mm_min: mv.feed_mm_min,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests;
