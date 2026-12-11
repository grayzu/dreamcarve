// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Contour heightmaps (`docs/specs/phase-7/contour-heightmap.md` and
//! its design addendum, "Data model → dc-project (format 34)"): the
//! filled paths an SVG drew, as the model stores them, and how they are
//! grouped into height regions (capability 172).
//!
//! A path keeps everything Group by can ask of it, so the grouping
//! stays a setting: its fill colour, its top-level group, its id and its
//! file. Its loops are closed polylines in millimetres, Y-up (ADR-0001),
//! on its file's own page, as the SVG reader made them.

use dc_geometry::Polyline;
use serde::{Deserialize, Serialize};

/// How height regions are told apart (capability 172). Saved as
/// `"colour"`, `"layer"`, `"path"` or `"file"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    /// One distinct fill colour a region.
    Colour,
    /// One top-level group a region.
    Layer,
    /// One path a region.
    Path,
    /// One file a region.
    File,
}

impl GroupBy {
    /// Every rule, in the order the sheet offers them.
    pub const ALL: [Self; 4] = [Self::Colour, Self::Layer, Self::Path, Self::File];

    /// The rule as a file and the command line write it.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Colour => "colour",
            Self::Layer => "layer",
            Self::Path => "path",
            Self::File => "file",
        }
    }

    /// The default for `paths` read from `files` files (capability 172):
    /// *File* for several files; for one, *Colour* when the paths have
    /// more than one fill colour, else *Layer* when they are in more
    /// than one top-level group, else *Path*.
    #[must_use]
    pub fn default_for(paths: &[ContourPath], files: usize) -> Self {
        let distinct = |key: fn(&ContourPath) -> &str| {
            let mut seen: Vec<&str> = Vec::new();
            for path in paths {
                let k = key(path);
                if !seen.contains(&k) {
                    seen.push(k);
                }
            }
            seen.len()
        };
        if files > 1 {
            Self::File
        } else if distinct(|p| &p.colour) > 1 {
            Self::Colour
        } else if distinct(|p| &p.layer) > 1 {
            Self::Layer
        } else {
            Self::Path
        }
    }
}

/// An SVG fill rule, as a path stores it. Saved as `"nonzero"` or
/// `"evenodd"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathFillRule {
    /// Inside where the winding number is not zero.
    Nonzero,
    /// Inside where a ray crosses an odd number of edges.
    Evenodd,
}

impl PathFillRule {
    /// The rule as `dc_geometry` reads it.
    #[must_use]
    pub const fn geometry(self) -> dc_geometry::FillRule {
        match self {
            Self::Nonzero => dc_geometry::FillRule::NonZero,
            Self::Evenodd => dc_geometry::FillRule::EvenOdd,
        }
    }
}

/// One filled path of a contour heightmap's drawing, in paint order
/// among the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContourPath {
    /// Which file it is in: an index into the drawing's files, 0 for one
    /// file.
    pub file: u32,
    /// Its element's id, or `path-N` (N counts the file's paths from 1).
    pub id: String,
    /// Its fill as `#rrggbb`, lower case.
    pub colour: String,
    /// The key of the top-level group it is in: the group's id, or
    /// `layer-N` for one with none; empty for a path directly under the
    /// root.
    pub layer: String,
    /// That group's name: its label, else its key; empty with no group.
    pub layer_name: String,
    /// Its fill rule.
    pub fill_rule: PathFillRule,
    /// Its closed loops, mm, Y-up, on its file's page.
    pub loops: Vec<Polyline>,
}

/// The name a region of paths with no top-level group is shown by.
pub const NO_LAYER_NAME: &str = "No layer";

/// One height region as `group_paths` finds it: its key, the name it is
/// listed by, its swatch, and its paths in paint order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionGroup {
    /// The grouping key: the colour, the layer's key, the path's id or
    /// the file's name.
    pub key: String,
    /// What the regions list calls it.
    pub name: String,
    /// Its first path's colour, `#rrggbb`.
    pub colour: String,
    /// Indices of its paths, in paint order.
    pub paths: Vec<usize>,
}

/// `paths` grouped by `by` into height regions, each where its first
/// path is in paint order (capability 172). `files` names the files, by
/// a path's [`ContourPath::file`]; with several, a path's key is
/// `file#id`, since an id is unique only in its file.
#[must_use]
pub fn group_paths(paths: &[ContourPath], files: &[String], by: GroupBy) -> Vec<RegionGroup> {
    let mut groups: Vec<RegionGroup> = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let file_name = usize::try_from(path.file)
            .ok()
            .and_then(|f| files.get(f))
            .cloned()
            .unwrap_or_else(|| format!("file-{}", path.file.saturating_add(1)));
        let (key, name) = match by {
            GroupBy::Colour => (path.colour.clone(), path.colour.clone()),
            GroupBy::Layer => (
                path.layer.clone(),
                if path.layer.is_empty() {
                    NO_LAYER_NAME.to_owned()
                } else {
                    path.layer_name.clone()
                },
            ),
            // A path's id is unique only in its file.
            GroupBy::Path if files.len() > 1 => {
                let key = format!("{file_name}#{}", path.id);
                (key.clone(), key)
            }
            GroupBy::Path => (path.id.clone(), path.id.clone()),
            GroupBy::File => (file_name.clone(), file_name),
        };
        match groups.iter_mut().find(|g| g.key == key) {
            Some(group) => group.paths.push(index),
            None => groups.push(RegionGroup {
                key,
                name,
                colour: path.colour.clone(),
                paths: vec![index],
            }),
        }
    }
    groups
}

#[cfg(test)]
mod tests;
