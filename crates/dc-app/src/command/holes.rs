// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `AddAlignmentHoles` (two-sided functional spec, capability 159;
//! `docs/specs/phase-7/two-sided-design.md`, "Alignment holes", step 4):
//! the circles where `dc_job::sides::alignment_holes` puts them, in a
//! group of their own, and one ordinary Drill on the top side through
//! them, as one undo step. They are ordinary shapes and an ordinary
//! operation: the user may move them, add more or delete them.

use dc_project::{Operation, Project};

use super::groups;
use crate::error::CommandError;

/// `project` with alignment holes of `diameter_mm`: the circles in a new
/// group `group`, named `hole` and a number, and `drill` naming them, on
/// the top side, through the stock, after the top side's last operation
/// ([`dc_job::sides::add_alignment_holes`], the one definition the window
/// and `dreamcarve sides holes` share). The project's groups are gathered
/// first, as every command that makes a group leaves them.
///
/// # Errors
///
/// What [`dc_job::sides::add_alignment_holes`] refuses, in the window's
/// words.
pub(super) fn add(
    project: &Project,
    diameter_mm: f64,
    group: &str,
    hole: &str,
    drill: &Operation,
) -> Result<Project, CommandError> {
    let mut gathered = project.clone();
    groups::gather(&mut gathered);
    Ok(dc_job::sides::add_alignment_holes(
        &gathered,
        diameter_mm,
        group,
        hole,
        drill,
    )?)
}
