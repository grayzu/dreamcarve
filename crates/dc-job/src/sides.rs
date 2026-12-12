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

use std::borrow::Cow;

mod edits;
mod holes;

pub use edits::{
    DEFAULT_FLIP, DEFAULT_HOLE_MM, KeepsTwoSides, ModelTabRefusal, SideEditError,
    add_alignment_holes, add_model_tab, as_shape_tabs, check_model_tab, drill_tool,
    hole_diameter_mm, keeps_two_sides, model_tabs_evenly, move_to_side, next_free_id, next_tab_id,
    set_model_tabs, set_sides,
};
pub use holes::{
    HOLE_CLEARANCE_LEAST_MM, HOLE_LATTICE_MM, HOLE_PAIR_TOLERANCE_MM, HOLE_ROWS_APART, Holes,
    NO_ALIGNMENT_HOLES_CODE, alignment_hint, alignment_holes, has_alignment_pair,
};

use dc_cam::{Move, MoveKind, Toolpath};
use dc_gcode::EmitOp;
use dc_project::{Board, Face, Project, SideError, Turn};

/// `project` as the machine sees it with `face` up, for a generator, a
/// check or a picture of that side ([`Project::on_side`], S30). A
/// project with one side is its own top view and is borrowed, so it is
/// cut exactly as it was before sides existed; a two-sided project's
/// view is made, for the top too, since it holds that side's operations
/// and Profile tabs alone.
///
/// # Errors
///
/// As [`Project::on_side`]: the bottom of a project with one side, or of
/// a stock that cannot be turned over.
pub fn view(project: &Project, face: Face) -> Result<Cow<'_, Project>, SideError> {
    if face == Face::Top && !project.stock.sides.is_two() {
        return Ok(Cow::Borrowed(project));
    }
    project.on_side(face).map(Cow::Owned)
}

/// Every side of `project` with its [`view`], in the order the sides
/// are cut: the top alone with one side, the top and then the bottom
/// with two.
///
/// # Errors
///
/// As [`view`], for a two-sided stock that cannot be turned over.
pub fn views(project: &Project) -> Result<Vec<(Face, Cow<'_, Project>)>, SideError> {
    let faces: &[Face] = if project.stock.sides.is_two() {
        &[Face::Top, Face::Bottom]
    } else {
        &[Face::Top]
    };
    faces
        .iter()
        .map(|&face| view(project, face).map(|view| (face, view)))
        .collect()
}

/// `generated` with every run of the bottom side of the stock brought
/// back to project space by [`to_project`]: where it cuts in the stock
/// as the project draws it, Z from the project's bed, so a bottom cut
/// rises from Z 0. For the 3D view and for any check that compares the
/// two sides. The runs of the top side, of a male board (which is never
/// turned over) and of a project with one side are as they were, and
/// nothing is copied when there is no bottom run.
///
/// A brought-back run is a picture of the cut, not something to emit:
/// its hole records, which are the emitter's and in the side's frame,
/// are dropped, and its operation is still the one its side's view has.
#[must_use]
pub fn in_project_space<'a>(project: &Project, generated: &'a [EmitOp]) -> Cow<'a, [EmitOp]> {
    brought_back(project, generated, to_project)
}

/// `generated` with every run of the bottom side of the stock drawn
/// where it is in the stock seen from the top: [`in_project_space`] in
/// plan, with each move's Z left as its own side cuts it (down from the
/// face that is up). What a flat picture of the whole job draws: the
/// marks that read a toolpath's descents and its rises over tabs read
/// them as cut.
#[must_use]
pub fn seen_from_the_top<'a>(project: &Project, generated: &'a [EmitOp]) -> Cow<'a, [EmitOp]> {
    brought_back(project, generated, |turn, toolpath| {
        let mut flat = to_project(turn, toolpath);
        for (mv, cut) in flat.moves.iter_mut().zip(&toolpath.moves) {
            mv.to.z = cut.to.z;
        }
        flat
    })
}

/// `generated` with the toolpath of each run of the bottom side of the
/// stock mapped by `map`.
fn brought_back<'a>(
    project: &Project,
    generated: &'a [EmitOp],
    map: impl Fn(&Turn, &Toolpath) -> Toolpath,
) -> Cow<'a, [EmitOp]> {
    let of_the_bottom = |run: &EmitOp| run.face == Face::Bottom && run.board == Board::Female;
    let Some(turn) = Turn::of(project)
        .ok()
        .filter(|_| generated.iter().any(of_the_bottom))
    else {
        return Cow::Borrowed(generated);
    };
    Cow::Owned(
        generated
            .iter()
            .map(|run| {
                if of_the_bottom(run) {
                    EmitOp {
                        toolpath: map(&turn, &run.toolpath),
                        holes: None,
                        ..run.clone()
                    }
                } else {
                    run.clone()
                }
            })
            .collect(),
    )
}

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
