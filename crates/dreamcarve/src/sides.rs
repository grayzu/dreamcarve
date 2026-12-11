// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `dreamcarve sides`: a two-sided project's sides from the command line
//! (`docs/specs/phase-7/two-sided.md`, capabilities 155, 159 and 160).
//!
//! - `sides set <dcv> one|two [--flip left-to-right|front-to-back]` cuts
//!   the stock from one side or two, and says how it is turned over;
//! - `sides move <dcv> <op> top|bottom` moves an operation to a side;
//! - `sides holes <dcv> [--diameter MM] [--tool ID] [--allowance MM]`
//!   adds pairs of alignment holes and the Drill through them.
//!
//! Each is the window's command made by the same function of
//! `dc_job::sides` (`set_sides`, `move_to_side`, `add_alignment_holes`),
//! so the file saved is the one the window saves, and a refusal is said
//! in the window's words. Like every command that saves, each first
//! places every enabled Profile's tab request and saves through
//! `dc_project::save`, staged and renamed into place.

use std::path::Path;
use std::process::ExitCode;

use dc_job::sides::{
    DEFAULT_FLIP, SideEditError, add_alignment_holes, drill_tool, hole_diameter_mm, move_to_side,
    set_sides,
};
use dc_project::{Face, Flip, Operation, OperationId, Project, Sides, ToolId};
use dreamcarve_shell::StagedFile;

use crate::cli::{Failure, FlipArg, SidesCommand, SidesCountArg};
use crate::export::load_project;
use crate::output::outln;

/// The names the window gives the holes' group and each hole, in
/// English (`dc_app`'s string table, `project.sides.holes_group` and
/// `holes_name`).
pub const HOLES_GROUP: &str = "Alignment holes";
/// Each hole's name, before its number.
pub const HOLE_NAME: &str = "Alignment hole";

/// Runs `sides <command>`.
pub fn run(command: &SidesCommand) -> Result<ExitCode, Failure> {
    match command {
        SidesCommand::Set { dcv, sides, flip } => set(dcv, *sides, *flip),
        SidesCommand::Move { dcv, op, side } => move_op(dcv, op, (*side).into()),
        SidesCommand::Copy { dcv, op, unlinked } => copy(dcv, op, !*unlinked),
        SidesCommand::Link { dcv, op, other } => link(dcv, op, other),
        SidesCommand::Unlink { dcv, op } => unlink(dcv, op),
        SidesCommand::Holes {
            dcv,
            diameter,
            tool,
            allowance,
        } => holes(dcv, *diameter, tool.as_deref(), *allowance),
    }?;
    Ok(ExitCode::SUCCESS)
}

/// The project at `dcv` with every enabled Profile's tab request placed.
fn load_placed(dcv: &Path) -> Result<Project, Failure> {
    let (raw, _) = load_project(dcv)?;
    let (project, warnings) = dc_cam::placed_tabs::place_requests(&raw).map_err(Failure::error)?;
    crate::tabs::print_warnings(&warnings);
    Ok(project)
}

/// Saves `project` to `dcv`.
fn save(dcv: &Path, project: &Project) -> Result<(), Failure> {
    let text = dc_project::save(project).map_err(Failure::error)?;
    Ok(StagedFile::write(dcv, text.as_bytes())?.commit()?)
}

/// A refusal, as the window says it: exit 1.
fn refused(error: SideEditError) -> Failure {
    Failure::error(error)
}

/// A flip in a sentence.
const fn flip_words(flip: Flip) -> &'static str {
    flip.describe()
}

/// `sides set`.
fn set(dcv: &Path, count: SidesCountArg, flip: Option<FlipArg>) -> Result<(), Failure> {
    let project = load_placed(dcv)?;
    let sides = match count {
        SidesCountArg::One => {
            if flip.is_some() {
                return Err(Failure::usage("--flip goes with two sides"));
            }
            Sides::One
        }
        SidesCountArg::Two => Sides::Two {
            flip: flip
                .map(Into::into)
                .or_else(|| project.stock.sides.flip())
                .unwrap_or(DEFAULT_FLIP),
        },
    };
    let next = set_sides(&project, sides).map_err(refused)?;
    save(dcv, &next)?;
    match sides.flip() {
        Some(flip) => outln!(
            "{} is cut from two sides, the stock turned over {}.",
            dcv.display(),
            flip_words(flip)
        )?,
        None => outln!("{} is cut from one side.", dcv.display())?,
    }
    Ok(())
}

/// `sides move`.
fn move_op(dcv: &Path, op: &str, face: Face) -> Result<(), Failure> {
    let project = load_placed(dcv)?;
    let id = OperationId::new(op);
    let next = move_to_side(&project, &id, face).map_err(refused)?;
    save(dcv, &next)?;
    let name = next
        .operations
        .iter()
        .find(|o| o.id() == &id)
        .map_or(op, Operation::name);
    outln!(
        "Moved `{op}` ({name}) to the {} side of {}.",
        face.as_str(),
        dcv.display()
    )?;
    Ok(())
}

/// The name of `id` in `project`, or the id.
fn name_of<'p>(project: &'p Project, id: &'p OperationId) -> &'p str {
    project
        .operations
        .iter()
        .find(|o| o.id() == id)
        .map_or(id.as_str(), Operation::name)
}

/// `sides copy`: the window's *Copy to the other side*
/// (`dc_job::twins::copy_to_other_side`).
fn copy(dcv: &Path, op: &str, linked: bool) -> Result<(), Failure> {
    let project = load_placed(dcv)?;
    let id = OperationId::new(op);
    let (next, new) =
        dc_job::twins::copy_to_other_side(&project, &id, linked).map_err(Failure::error)?;
    save(dcv, &next)?;
    let face = next
        .operations
        .iter()
        .find(|o| o.id() == &new)
        .map_or(Face::Bottom, Operation::face);
    let what = if linked { "the twin of" } else { "a copy of" };
    outln!(
        "Made `{new}` ({}) on the {} side of {}, {what} `{op}`.",
        name_of(&next, &new),
        face.as_str(),
        dcv.display()
    )?;
    Ok(())
}

/// `sides link`: the window's *Link to…* (`dc_job::twins::link`).
fn link(dcv: &Path, op: &str, other: &str) -> Result<(), Failure> {
    let project = load_placed(dcv)?;
    let (from, to) = (OperationId::new(op), OperationId::new(other));
    let changed = dc_job::twins::changes_on_link(&project, &from, &to).map_err(Failure::error)?;
    let next = dc_job::twins::link(&project, &from, &to).map_err(Failure::error)?;
    save(dcv, &next)?;
    let what = if changed.is_empty() {
        "nothing changed".to_owned()
    } else {
        format!("{} took `{op}`'s {}", other, changed.join(", "))
    };
    outln!(
        "Linked `{op}` and `{other}` as twins in {}: {what}.",
        dcv.display()
    )?;
    Ok(())
}

/// `sides unlink` (`dc_job::twins::unlink`).
fn unlink(dcv: &Path, op: &str) -> Result<(), Failure> {
    let project = load_placed(dcv)?;
    let id = OperationId::new(op);
    let next = dc_job::twins::unlink(&project, &id).map_err(Failure::error)?;
    save(dcv, &next)?;
    outln!(
        "Unlinked `{op}` in {}; both keep their settings.",
        dcv.display()
    )?;
    Ok(())
}

/// `sides holes`.
fn holes(
    dcv: &Path,
    diameter_mm: Option<f64>,
    tool: Option<&str>,
    allowance_mm: Option<f64>,
) -> Result<(), Failure> {
    let project = load_placed(dcv)?;
    let tool = match tool {
        Some(id) => {
            let id = ToolId::new(id);
            if !project.tools.iter().any(|t| t.id == id) {
                return Err(Failure::error(format!("the project has no tool `{id}`")));
            }
            id
        }
        None => drill_tool(&project).unwrap_or_else(|| ToolId::new("")),
    };
    let mut drill = dc_job::project_from::new_drill(&project, Vec::new(), tool);
    if let Some(allowance_mm) = allowance_mm {
        if !(allowance_mm.is_finite() && allowance_mm >= 0.0) {
            return Err(Failure::usage(format!(
                "--allowance must be 0 mm or more, not {allowance_mm}"
            )));
        }
        drill.through_cut_allowance_mm = allowance_mm;
    }
    let diameter_mm = diameter_mm.unwrap_or_else(|| hole_diameter_mm(&project));
    let next = add_alignment_holes(
        &project,
        diameter_mm,
        HOLES_GROUP,
        HOLE_NAME,
        &Operation::Drill(drill.clone()),
    )
    .map_err(refused)?;
    save(dcv, &next)?;
    let added: Vec<&dc_project::FeatureInstance> = next
        .instances
        .iter()
        .filter(|i| !project.instances.iter().any(|p| p.id == i.id))
        .collect();
    for instance in &added {
        let at = instance.transform.apply(dc_geometry::Point::new(0.0, 0.0));
        outln!(
            "Added `{}` ({}) at {:.3}, {:.3} mm.",
            instance.id,
            instance.name,
            at.x,
            at.y
        )?;
    }
    outln!(
        "Added {} alignment holes of {diameter_mm:.3} mm and Drill `{}` ({}) through them on the top side; {} saved.",
        added.len(),
        drill.id,
        drill.name,
        dcv.display()
    )?;
    Ok(())
}
