// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Adding a contour heightmap (`docs/specs/phase-7/contour-heightmap.md`,
//! capabilities 171 to 174; design addendum, "dc-job"): the filled paths
//! of one SVG, or of one file a region, placed on the stock as a
//! heightmap is, its top `top_mm` below the stock top and its relief
//! `depth_mm` deep.

use super::{Piece, SourceFile, bottom_under, check_heights, model_source, placed, setting};
use super::{Placed, stock_top_mm};
pub use edits::{ContourEdit, RegionRow, RegionTable, Span, change_contour, region_table};
pub use edits::{invert_contour, model_format_refused, natural_order};

mod edits;
mod update;
use crate::error::JobError;
use dc_geometry::{MAX_COORDINATE_MM, Polyline, Region};
use dc_import::contour::ReadRegions;
use dc_project::{
    ContourDrawing, ContourModel, GroupBy, ModelShape, Project, RestLevel, round_length_mm,
};
use std::sync::Arc;
pub use update::{RegionsReport, redrawn, rematch};

/// How far apart two files' pages may be and still register, mm
/// (capability 173).
pub const PAGE_TOLERANCE_MM: f64 = 0.01;

/// What the user chooses when a contour heightmap is added (capability
/// 174; the sheet and `model add`).
#[derive(Debug, Clone, PartialEq)]
pub struct ContourChoice {
    /// The model's name.
    pub name: String,
    /// How regions are told apart; `None` takes capability 172's default.
    pub group_by: Option<GroupBy>,
    /// Top: how far below the stock top the highest level is, mm.
    pub top_mm: f64,
    /// Depth: from the highest level to the lowest, mm, above 0.
    pub depth_mm: f64,
    /// Invert: *Regions go down*.
    pub inverted: bool,
    /// Band margin, mm, 0 or more.
    pub margin_mm: f64,
    /// The Rest; `None` follows Invert.
    pub rest: Option<RestLevel>,
    /// The page's width as placed, mm; `None` keeps the drawing's.
    pub width_mm: Option<f64>,
}

/// One file of a contour heightmap, as read.
#[derive(Debug, Clone, PartialEq)]
pub struct ContourFile {
    /// Its name, for the File key.
    pub name: String,
    /// What `dc_import::contour::read_regions` read of it.
    pub read: ReadRegions,
    /// Where it was read from, recorded as the model's source.
    pub source: Option<SourceFile>,
}

/// The contour heightmap of `files` (one, or one a region in their
/// order), placed for `project`: its page's bottom-left corner at the
/// stock's, its top `choice.top_mm` below the stock top and its bottom
/// `choice.depth_mm` under that, every region included and spaced
/// evenly. The definition's profiles are its footprint.
///
/// # Errors
///
/// [`JobError::ModelSetting`] for no file, no filled region, a Depth not
/// above 0, a margin below 0 or a width that is no length;
/// [`JobError::ContourPagesDiffer`] for pages that differ by more than
/// [`PAGE_TOLERANCE_MM`]; [`JobError::ModelOutOfRange`] for heights that
/// cannot be stored.
pub fn place_contour(
    project: &Project,
    files: &[ContourFile],
    choice: &ContourChoice,
) -> Result<Placed, JobError> {
    let model = contour_model(files, choice)?;
    let source = files.first().and_then(|f| f.source.as_ref());
    place_contour_model(
        project,
        &choice.name,
        source,
        model,
        Span {
            top_mm: choice.top_mm,
            depth_mm: choice.depth_mm,
        },
    )
}

/// `model`, made already ([`contour_model`]) and perhaps changed
/// ([`change_contour`]), placed for `project` as `name` with its file
/// `source`, its Top and Depth `span`.
///
/// # Errors
///
/// As [`place_contour`].
pub fn place_contour_model(
    project: &Project,
    name: &str,
    source: Option<&SourceFile>,
    model: ContourModel,
    span: Span,
) -> Result<Placed, JobError> {
    let outline = footprint_outline(&model)?;
    if !span.top_mm.is_finite() {
        return Err(setting("top_mm", span.top_mm, "a depth in mm"));
    }
    let z_top_mm = round_length_mm(stock_top_mm(project) - span.top_mm);
    let z_bottom_mm = bottom_under(z_top_mm, span.depth_mm)?;
    check_heights(name, z_top_mm, z_bottom_mm)?;
    let piece = Piece {
        name: name.to_owned(),
        source: source.map(|s| model_source(s, 0)),
        shape: ModelShape::Contour(model),
        outline,
        z_top_mm,
        z_bottom_mm,
    };
    Ok(placed(project, name, vec![piece]))
}

/// The model `files` make as `choice` says, every region included and
/// spaced evenly, not yet placed: what the model sheet changes before
/// it is added.
///
/// # Errors
///
/// As [`place_contour`], but the heights.
pub fn contour_model(
    files: &[ContourFile],
    choice: &ContourChoice,
) -> Result<ContourModel, JobError> {
    let first = files
        .first()
        .ok_or_else(|| setting("files", 0.0, "at least one SVG"))?;
    let (page_w, page_h) = (first.read.page_width_mm, first.read.page_height_mm);
    let mut paths = Vec::new();
    for (index, file) in files.iter().enumerate() {
        if (file.read.page_width_mm - page_w).abs() > PAGE_TOLERANCE_MM
            || (file.read.page_height_mm - page_h).abs() > PAGE_TOLERANCE_MM
        {
            return Err(JobError::ContourPagesDiffer {
                first: first.name.clone(),
                first_w_mm: page_w,
                first_h_mm: page_h,
                other: file.name.clone(),
                other_w_mm: file.read.page_width_mm,
                other_h_mm: file.read.page_height_mm,
            });
        }
        let file_index = u32::try_from(index).unwrap_or(u32::MAX);
        paths.extend(file.read.paths.iter().cloned().map(|mut path| {
            path.file = file_index;
            path
        }));
    }
    if paths.is_empty() {
        return Err(setting(
            "regions",
            0.0,
            "at least one filled, closed region",
        ));
    }
    if !(choice.margin_mm.is_finite() && choice.margin_mm >= 0.0) {
        return Err(setting("margin_mm", choice.margin_mm, "0 or more"));
    }
    let width_mm = round_length_mm(choice.width_mm.unwrap_or(page_w));
    if !(width_mm.is_finite() && width_mm > 0.0 && width_mm <= MAX_COORDINATE_MM) {
        return Err(setting("width_mm", width_mm, "a length above 0"));
    }
    let height_mm = round_length_mm(width_mm * page_h / page_w);
    let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
    let group_by = choice
        .group_by
        .unwrap_or_else(|| GroupBy::default_for(&paths, files.len()));
    let drawing = Arc::new(ContourDrawing::new(page_w, page_h, names, paths));
    let mut model = ContourModel {
        width_mm,
        height_mm,
        group_by,
        inverted: choice.inverted,
        margin_mm: choice.margin_mm,
        rest: choice.rest,
        custom: false,
        rows: Vec::new(),
        rest_place: None,
        more_sources: files
            .iter()
            .skip(1)
            .filter_map(|f| f.source.as_ref().map(|s| model_source(s, 0)))
            .collect(),
        drawing,
    };
    model.rows = ContourModel::fresh_rows(&model.groups());
    footprint_outline(&model)?;
    Ok(model)
}

/// A contour heightmap's outline: its footprint's outer edges.
///
/// # Errors
///
/// [`JobError::ModelSetting`] when the model's sizes cannot be read, or
/// it has no area.
pub fn footprint_outline(model: &ContourModel) -> Result<Vec<Polyline>, JobError> {
    let parts = model
        .parts()
        .map_err(|_| setting("width_mm", model.width_mm, "a length above 0"))?;
    let outline: Vec<Polyline> = parts
        .footprint
        .iter()
        .map(Region::outer)
        .map(|c| c.polyline().clone())
        .collect();
    if outline.is_empty() {
        return Err(setting("regions", 0.0, "at least one included region"));
    }
    Ok(outline)
}
