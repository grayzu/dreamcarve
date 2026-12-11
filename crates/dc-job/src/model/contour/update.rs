// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Updating a contour heightmap from its files (contour heightmap
//! addendum, capability 179, acceptance 216; slice 42). A file read
//! again replaces its own paths in the drawing; the regions are then
//! matched to the rows by key. When the keys are the same, in the same
//! stacking order, the regions **match**: every setting stays, and only
//! the geometry is new. When they differ, a key still there keeps its
//! Include and its custom height; a new key goes where the file puts it,
//! spaced with the rest when the spacing is even, or at the height of
//! the region beneath it and marked to be confirmed when it is custom;
//! a key gone is listed. A custom height is never dropped without a
//! word.

use std::sync::Arc;

use dc_import::contour::ReadRegions;
use dc_project::{ContourDrawing, ContourModel, ContourPath, HeightRow};

use super::PAGE_TOLERANCE_MM;
use crate::error::JobError;

/// How the regions of a contour heightmap read again stand against its
/// rows ([`rematch`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionsReport {
    /// Whether the keys are the same, in the same stacking order: every
    /// setting stays, and following (capability 139) may take it unasked.
    pub matched: bool,
    /// How many regions there are now.
    pub total: usize,
    /// How many regions that are still there have other geometry.
    pub changed: usize,
    /// The keys the file gained, in the order they now stand.
    pub added: Vec<String>,
    /// The keys the file lost; with a custom height of its own among them
    /// when it had one, said by name.
    pub gone: Vec<String>,
}

impl RegionsReport {
    /// What changed, in the CLI's words: *regions changed: 1 of 5*, and
    /// the keys added and gone.
    #[must_use]
    pub fn line(&self) -> String {
        let mut parts = vec![format!(
            "regions changed: {} of {}",
            self.changed, self.total
        )];
        if !self.added.is_empty() {
            parts.push(format!("added: {}", self.added.join(", ")));
        }
        if !self.gone.is_empty() {
            parts.push(format!("gone: {}", self.gone.join(", ")));
        }
        parts.join(" · ")
    }
}

/// `model`'s drawing with the paths of its file `file` (0 its first)
/// replaced by `read`'s.
///
/// # Errors
///
/// [`JobError::ContourPagesDiffer`] when `read`'s page is not the
/// drawing's, within [`PAGE_TOLERANCE_MM`].
pub fn redrawn(
    model: &ContourModel,
    file: u32,
    read: &ReadRegions,
) -> Result<ContourDrawing, JobError> {
    let drawing = &model.drawing;
    let name = |k: u32| {
        usize::try_from(k)
            .ok()
            .and_then(|k| drawing.files().get(k))
            .cloned()
            .unwrap_or_default()
    };
    if (read.page_width_mm - drawing.page_width_mm()).abs() > PAGE_TOLERANCE_MM
        || (read.page_height_mm - drawing.page_height_mm()).abs() > PAGE_TOLERANCE_MM
    {
        return Err(JobError::ContourPagesDiffer {
            first: name(0),
            first_w_mm: drawing.page_width_mm(),
            first_h_mm: drawing.page_height_mm(),
            other: name(file),
            other_w_mm: read.page_width_mm,
            other_h_mm: read.page_height_mm,
        });
    }
    // The file's paths take the place its old ones had in paint order.
    let mut paths: Vec<ContourPath> = Vec::with_capacity(drawing.paths().len());
    let mut placed = false;
    let fresh = || {
        read.paths.iter().cloned().map(|mut path| {
            path.file = file;
            path
        })
    };
    for path in drawing.paths() {
        if path.file == file {
            if !placed {
                paths.extend(fresh());
                placed = true;
            }
        } else {
            paths.push(path.clone());
        }
    }
    if !placed {
        paths.extend(fresh());
    }
    Ok(ContourDrawing::new(
        drawing.page_width_mm(),
        drawing.page_height_mm(),
        drawing.files().to_vec(),
        paths,
    ))
}

/// `model` with the drawing `drawing`, its rows matched by key
/// (capability 179), and what that did.
#[must_use]
pub fn rematch(model: &ContourModel, drawing: ContourDrawing) -> (ContourModel, RegionsReport) {
    let old_groups = model.groups();
    let mut next = ContourModel {
        drawing: Arc::new(drawing),
        ..model.clone()
    };
    let groups = next.groups();
    let new_keys: Vec<&str> = groups.iter().map(|g| g.key.as_str()).collect();
    let old_keys: Vec<&str> = model.rows.iter().map(|r| r.key.as_str()).collect();
    // The paint order of the new file, for keys the rows do not have.
    let gone: Vec<String> = model
        .rows
        .iter()
        .filter(|r| !new_keys.contains(&r.key.as_str()))
        .map(|r| match r.place {
            Some(_) if model.custom => format!("{} (its custom height)", r.key),
            _ => r.key.clone(),
        })
        .collect();
    let mut rows: Vec<HeightRow> = model
        .rows
        .iter()
        .filter(|r| new_keys.contains(&r.key.as_str()))
        .cloned()
        .collect();
    let mut added = Vec::new();
    for (k, key) in new_keys.iter().enumerate() {
        if rows.iter().any(|r| r.key == *key) {
            continue;
        }
        // After the nearest key painted before it that has a row.
        let at = new_keys
            .get(..k)
            .unwrap_or_default()
            .iter()
            .rev()
            .find_map(|before| rows.iter().position(|r| r.key == *before))
            .map_or(0, |p| p + 1);
        let beneath = rows
            .get(..at)
            .unwrap_or_default()
            .iter()
            .rev()
            .find(|r| r.include)
            .and_then(|r| r.place);
        rows.insert(
            at,
            HeightRow {
                key: (*key).to_owned(),
                include: true,
                place: model.custom.then(|| beneath.unwrap_or(1.0)),
            },
        );
        added.push((*key).to_owned());
    }
    next.rows = rows;
    let matched = old_keys == next.rows.iter().map(|r| r.key.as_str()).collect::<Vec<_>>();
    let changed = next
        .rows
        .iter()
        .filter(|r| !added.contains(&r.key))
        .filter(|r| paths_of(model, &old_groups, &r.key) != paths_of(&next, &groups, &r.key))
        .count();
    let report = RegionsReport {
        matched,
        total: next.rows.len(),
        changed,
        added,
        gone,
    };
    (next, report)
}

/// The loops and fill rules of the region `key` of `model`, grouped as
/// `groups`, in paint order: what says whether its geometry changed.
fn paths_of<'a>(
    model: &'a ContourModel,
    groups: &[dc_project::RegionGroup],
    key: &str,
) -> Vec<(&'a Vec<dc_geometry::Polyline>, dc_project::PathFillRule)> {
    groups
        .iter()
        .find(|g| g.key == key)
        .map(|g| {
            g.paths
                .iter()
                .filter_map(|&k| model.drawing.paths().get(k))
                .map(|p| (&p.loops, p.fill_rule))
                .collect()
        })
        .unwrap_or_default()
}
