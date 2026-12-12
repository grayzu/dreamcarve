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

use crate::model_data::{ModelError, ModelSource};
use dc_geometry::terrace::{Parts, Stack, Terraces, visible_parts};
use dc_geometry::{Digest, Point, Polyline, Rect, Region, Vertex, resolve_fill, union};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, OnceLock};

/// How height regions are told apart (capability 172). Saved as
/// `"color"`, `"layer"`, `"path"` or `"file"`; `"colour"` is read as
/// `"color"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    /// One distinct fill colour a region.
    #[serde(rename = "color", alias = "colour")]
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
            Self::Colour => "color",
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
    /// Its fill as `#rrggbb`, lower case. Saved as `color`; `colour` is
    /// read as well.
    #[serde(rename = "color", alias = "colour")]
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

/// The most height regions a contour heightmap may have (capability
/// 178, `contour_too_many_regions`).
pub const MAX_CONTOUR_REGIONS: usize = 256;

/// The most loops its drawing may have.
pub const MAX_CONTOUR_LOOPS: usize = 200_000;

/// How finely a drawing's arcs are flattened when it is scaled, mm.
const SCALE_TOLERANCE_MM: f64 = 0.001;

/// What stands beyond a contour heightmap's footprint (capability 174's
/// Rest). Saved as `"bottom"` or `"top"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestLevel {
    /// *Cleared to the bottom*: the model's bottom, Top + Depth.
    Bottom,
    /// *Left at the Top*.
    Top,
}

/// One height region's row: its key, whether it is included, and its
/// custom place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeightRow {
    /// The grouping key ([`RegionGroup::key`]).
    pub key: String,
    /// Whether the region is part of the model; one left out is as if it
    /// were not drawn.
    pub include: bool,
    /// Its custom height as a place in the range, 0 at the Top to 1 at
    /// the bottom; read only while custom heights are on, and kept while
    /// the region is left out so it comes back at its own height.
    #[serde(deserialize_with = "Option::deserialize")]
    pub place: Option<f64>,
}

/// A contour heightmap (capability 171): an SVG's filled paths and how
/// they become heights. Its heights are fractions, 0 its bottom and 1 its
/// top, which the instance's `z_bottom_mm` and `z_top_mm` place, as a
/// picture's are: so Top and Depth are the instance's (design addendum,
/// open question 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContourModel {
    /// The page's width as placed, mm, above 0: the drawing is scaled
    /// from its own page to this (capability 177).
    #[serde(deserialize_with = "crate::units_input::mm")]
    pub width_mm: f64,
    /// The page's height as placed, mm, above 0.
    #[serde(deserialize_with = "crate::units_input::mm")]
    pub height_mm: f64,
    /// How the paths are grouped into height regions.
    pub group_by: GroupBy,
    /// On, each region painted over another stands deeper (*Regions go
    /// down*); off, higher.
    pub inverted: bool,
    /// Band margin, mm, 0 or more.
    #[serde(deserialize_with = "crate::units_input::mm")]
    pub margin_mm: f64,
    /// The Rest; `None` follows Invert: the bottom going up, the Top
    /// going down.
    #[serde(deserialize_with = "Option::deserialize")]
    pub rest: Option<RestLevel>,
    /// Custom heights on: the rows' places are read. Off, the levels are
    /// spaced evenly.
    pub custom: bool,
    /// The height regions in stacking order, bottom first.
    pub rows: Vec<HeightRow>,
    /// The Rest's place under custom heights, 0 at the Top to 1 at the
    /// bottom.
    #[serde(deserialize_with = "Option::deserialize")]
    pub rest_place: Option<f64>,
    /// The files after the first (one file per region), in order; the
    /// first is the model's own `source`.
    pub more_sources: Vec<ModelSource>,
    /// The paths, as read.
    pub drawing: Arc<ContourDrawing>,
}

/// A contour heightmap's paths as the files drew them, in paint order,
/// with the page they are on. Private, with a memo, as a mesh's data is:
/// what is behind an [`Arc`] in many snapshots must not change under
/// them.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContourDrawing {
    #[serde(deserialize_with = "crate::units_input::mm")]
    page_width_mm: f64,
    #[serde(deserialize_with = "crate::units_input::mm")]
    page_height_mm: f64,
    files: Vec<String>,
    paths: Vec<ContourPath>,
    #[serde(skip)]
    key: OnceLock<u64>,
    #[serde(skip)]
    parts: Mutex<Option<(u64, Arc<Parts>)>>,
}

impl Clone for ContourDrawing {
    fn clone(&self) -> Self {
        Self::new(
            self.page_width_mm,
            self.page_height_mm,
            self.files.clone(),
            self.paths.clone(),
        )
    }
}

impl PartialEq for ContourDrawing {
    fn eq(&self, other: &Self) -> bool {
        self.page_width_mm.to_bits() == other.page_width_mm.to_bits()
            && self.page_height_mm.to_bits() == other.page_height_mm.to_bits()
            && self.files == other.files
            && self.paths == other.paths
    }
}

impl ContourDrawing {
    /// A drawing of `paths` on a page `page_width_mm × page_height_mm`,
    /// read from `files` (by name, in order).
    #[must_use]
    pub fn new(
        page_width_mm: f64,
        page_height_mm: f64,
        files: Vec<String>,
        paths: Vec<ContourPath>,
    ) -> Self {
        Self {
            page_width_mm,
            page_height_mm,
            files,
            paths,
            key: OnceLock::new(),
            parts: Mutex::new(None),
        }
    }

    /// The page's width, mm.
    #[must_use]
    pub fn page_width_mm(&self) -> f64 {
        self.page_width_mm
    }

    /// The page's height, mm.
    #[must_use]
    pub fn page_height_mm(&self) -> f64 {
        self.page_height_mm
    }

    /// The files' names, in order.
    #[must_use]
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// The paths, in paint order.
    #[must_use]
    pub fn paths(&self) -> &[ContourPath] {
        &self.paths
    }

    /// A hash of the stored drawing, worked out once.
    #[must_use]
    pub fn key(&self) -> u64 {
        *self.key.get_or_init(|| {
            let mut digest = Digest::new();
            digest.f64(self.page_width_mm);
            digest.f64(self.page_height_mm);
            for file in &self.files {
                digest.bytes(file.as_bytes());
                digest.bytes(b"|");
            }
            for path in &self.paths {
                digest.u64(u64::from(path.file));
                for text in [&path.id, &path.colour, &path.layer, &path.layer_name] {
                    digest.bytes(text.as_bytes());
                    digest.bytes(b"|");
                }
                digest.u64(match path.fill_rule {
                    PathFillRule::Nonzero => 0,
                    PathFillRule::Evenodd => 1,
                });
                for polyline in &path.loops {
                    digest.u64(u64::from(polyline.is_closed()));
                    for v in polyline.vertices() {
                        digest.f64(v.x);
                        digest.f64(v.y);
                        digest.f64(v.bulge);
                    }
                    digest.bytes(b";");
                }
            }
            digest.finish()
        })
    }

    /// How many loops and vertices the paths hold.
    #[must_use]
    pub fn counts(&self) -> (usize, usize) {
        let loops = self.paths.iter().map(|p| p.loops.len()).sum();
        let vertices = self
            .paths
            .iter()
            .flat_map(|p| &p.loops)
            .map(|l| l.vertices().len())
            .sum();
        (loops, vertices)
    }
}

/// The levels of a contour heightmap as fractions of its height, 0 its
/// bottom and 1 its top (capability 174; design addendum, "Levels").
#[derive(Debug, Clone, PartialEq)]
pub struct Levels {
    /// Each row's level, in row order; `None` for a row left out.
    pub rows: Vec<Option<f64>>,
    /// The band's level, and of any area the drawing encloses.
    pub band: f64,
    /// The Rest's level, beyond the footprint.
    pub rest: f64,
    /// Whether the level the stack starts from shows, and so is a level
    /// of the even spacing.
    pub start_shows: bool,
}

impl ContourModel {
    /// The height regions of the drawing as Group by finds them, each
    /// where its first path is in paint order.
    #[must_use]
    pub fn groups(&self) -> Vec<RegionGroup> {
        group_paths(self.drawing.paths(), self.drawing.files(), self.group_by)
    }

    /// The Rest as set, or as it follows Invert.
    #[must_use]
    pub fn rest_level(&self) -> RestLevel {
        self.rest.unwrap_or(if self.inverted {
            RestLevel::Top
        } else {
            RestLevel::Bottom
        })
    }

    /// The rows for a fresh grouping: every group, in paint order,
    /// included, with no custom place.
    #[must_use]
    pub fn fresh_rows(groups: &[RegionGroup]) -> Vec<HeightRow> {
        groups
            .iter()
            .map(|g| HeightRow {
                key: g.key.clone(),
                include: true,
                place: None,
            })
            .collect()
    }

    /// The included rows' areas in stacking order, each its paths' fills
    /// united, scaled from the drawing's page to the model's: what the
    /// stack is made of. A row whose key no path has is empty.
    fn stack_regions(&self) -> Result<Vec<Vec<Region>>, ModelError> {
        self.check_size()?;
        let (sx, sy) = (
            self.width_mm / self.drawing.page_width_mm,
            self.height_mm / self.drawing.page_height_mm,
        );
        let groups = self.groups();
        let mut out = Vec::new();
        for row in self.rows.iter().filter(|r| r.include) {
            let Some(group) = groups.iter().find(|g| g.key == row.key) else {
                // Kept in step with the rows: validation names the key.
                out.push(Vec::new());
                continue;
            };
            let mut area: Vec<Region> = Vec::new();
            for &index in &group.paths {
                let Some(path) = self.drawing.paths.get(index) else {
                    continue;
                };
                let scaled: Vec<Polyline> = path.loops.iter().map(|l| scaled(l, sx, sy)).collect();
                let fill = resolve_fill(&scaled, path.fill_rule.geometry(), SCALE_TOLERANCE_MM);
                area = if area.is_empty() {
                    fill
                } else {
                    union(&area, &fill, SCALE_TOLERANCE_MM)
                };
            }
            out.push(area);
        }
        Ok(out)
    }

    fn check_size(&self) -> Result<(), ModelError> {
        for (field, value) in [
            ("width_mm", self.width_mm),
            ("height_mm", self.height_mm),
            ("page_width_mm", self.drawing.page_width_mm),
            ("page_height_mm", self.drawing.page_height_mm),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(ModelError::Setting {
                    field,
                    value,
                    expected: "above 0",
                });
            }
        }
        if !(self.margin_mm.is_finite() && self.margin_mm >= 0.0) {
            return Err(ModelError::Setting {
                field: "margin_mm",
                value: self.margin_mm,
                expected: "0 or more",
            });
        }
        Ok(())
    }

    /// The key of everything the parts are made from.
    fn parts_key(&self) -> u64 {
        let mut digest = Digest::new();
        digest.bytes(self.group_by.tag().as_bytes());
        for row in self.rows.iter().filter(|r| r.include) {
            digest.bytes(row.key.as_bytes());
            digest.bytes(b"|");
        }
        digest.f64(self.width_mm);
        digest.f64(self.height_mm);
        digest.f64(self.margin_mm);
        digest.finish()
    }

    /// The visible parts, the band and the footprint, in definition
    /// space: worked out once for a grouping, an order, Include, a size
    /// and a margin, and kept beside the drawing.
    ///
    /// # Errors
    ///
    /// [`ModelError::Setting`] for a size or a margin that is no length.
    pub fn parts(&self) -> Result<Arc<Parts>, ModelError> {
        let key = self.parts_key();
        if let Ok(memo) = self.drawing.parts.try_lock()
            && let Some((kept, parts)) = memo.as_ref()
            && *kept == key
        {
            return Ok(Arc::clone(parts));
        }
        let regions = self.stack_regions()?;
        let parts = Arc::new(visible_parts(&Stack {
            page: Rect {
                min: Point::new(0.0, 0.0),
                max: Point::new(self.width_mm, self.height_mm),
            },
            regions: &regions,
            margin_mm: self.margin_mm,
        }));
        if let Ok(mut memo) = self.drawing.parts.try_lock() {
            *memo = Some((key, Arc::clone(&parts)));
        }
        Ok(parts)
    }

    /// The levels as fractions (capability 174): even or custom, the
    /// band's and the Rest's, for `parts` (whether the start level
    /// shows).
    #[must_use]
    pub fn levels(&self, parts: &Parts) -> Levels {
        let rest = self.rest_level();
        let included: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.include)
            .map(|(k, _)| k)
            .collect();
        let start_shows = if self.inverted {
            parts.band_shows || (rest == RestLevel::Top && parts.page_uncovered)
        } else {
            rest == RestLevel::Bottom && parts.page_uncovered
        };
        let mut rows = vec![None; self.rows.len()];
        if self.custom {
            for &k in &included {
                let place = self.rows.get(k).and_then(|r| r.place).unwrap_or(0.0);
                if let Some(slot) = rows.get_mut(k) {
                    *slot = Some(1.0 - place);
                }
            }
        } else {
            let start = usize::from(start_shows);
            let n = included.len() + start;
            for (i, &k) in included.iter().enumerate() {
                // At most 256 regions: exact.
                #[expect(clippy::cast_precision_loss, reason = "under 300, exact")]
                let up = if n <= 1 {
                    1.0
                } else {
                    (i + start) as f64 / (n - 1) as f64
                };
                if let Some(slot) = rows.get_mut(k) {
                    *slot = Some(if self.inverted { 1.0 - up } else { up });
                }
            }
        }
        let lowest = rows.iter().flatten().copied().reduce(f64::min);
        let band = if self.inverted {
            1.0
        } else {
            lowest.unwrap_or(1.0)
        };
        let rest = match (self.custom, self.rest_place) {
            (true, Some(place)) => 1.0 - place,
            _ => match rest {
                RestLevel::Bottom => 0.0,
                RestLevel::Top => 1.0,
            },
        };
        Levels {
            rows,
            band,
            rest,
            start_shows,
        }
    }

    /// The model as terraces in definition space, heights as fractions
    /// (design addendum, "Reading it"): each included row's visible part
    /// at its level, the band at the band's, the Rest beyond.
    ///
    /// # Errors
    ///
    /// As [`Self::parts`]; and [`ModelError::Setting`] for a place that
    /// is not a number.
    pub fn local_terraces(&self) -> Result<Terraces, ModelError> {
        let parts = self.parts()?;
        let levels = self.levels(&parts);
        let mut flat: Vec<(Vec<Region>, f64)> = Vec::new();
        let mut visible = parts.visible.iter();
        for level in &levels.rows {
            let Some(fraction) = level else {
                continue;
            };
            // `visible` holds the included rows' parts, in order.
            if let Some(part) = visible.next()
                && !part.is_empty()
            {
                flat.push((part.clone(), *fraction));
            }
        }
        if !parts.band.is_empty() {
            flat.push((parts.band.clone(), levels.band));
        }
        Terraces::new(&flat, &parts.footprint, levels.rest).map_err(|_| ModelError::Setting {
            field: "rows",
            value: f64::NAN,
            expected: "a height for every row that is a number",
        })
    }

    /// A hash of every setting the heights are read from, and the
    /// drawing's key.
    pub(crate) fn digest(&self, digest: &mut Digest) {
        digest.bytes(b"contour");
        digest.u64(self.drawing.key());
        digest.u64(self.parts_key());
        digest.u64(u64::from(self.inverted));
        digest.u64(u64::from(self.custom));
        digest.u64(match self.rest {
            None => 0,
            Some(RestLevel::Bottom) => 1,
            Some(RestLevel::Top) => 2,
        });
        for row in &self.rows {
            digest.bytes(row.key.as_bytes());
            digest.u64(u64::from(row.include));
            digest.f64(row.place.unwrap_or(f64::NAN));
        }
        digest.f64(self.rest_place.unwrap_or(f64::NAN));
    }
}

/// `polyline` scaled by `sx` and `sy` about the origin, its arcs
/// flattened first when the scale is not uniform (an arc so scaled is no
/// arc).
fn scaled(polyline: &Polyline, sx: f64, sy: f64) -> Polyline {
    let uniform = (sx - sy).abs() <= f64::EPSILON * sx.abs().max(sy.abs());
    let source = if uniform {
        polyline.clone()
    } else {
        polyline.with_arcs_flattened(SCALE_TOLERANCE_MM)
    };
    let mirrored = (sx < 0.0) != (sy < 0.0);
    Polyline::new(
        source
            .vertices()
            .iter()
            .map(|v| {
                Vertex::new(
                    v.x * sx,
                    v.y * sy,
                    if mirrored { -v.bulge } else { v.bulge },
                )
            })
            .collect(),
        source.is_closed(),
    )
}

#[cfg(test)]
mod tests;
