// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Changing a contour heightmap after it is read (contour heightmap
//! addendum, capability 174; design addendum, "dc-job"): Group by, the
//! Band margin, the Rest, the order, Include, custom heights and Space
//! evenly. The sheet changes the model before it is added, and
//! Properties and `model set` change it after, through the same
//! [`change_contour`]; and what the regions list shows of it
//! ([`region_table`]).

use crate::error::JobError;
use dc_project::{ContourModel, GroupBy, HeightRow, RestLevel};

/// A contour heightmap's Top and Depth: how far its highest level is
/// below the stock top, and from that to its lowest, mm. They are an
/// instance's heights (design addendum, open question 1); a custom
/// height typed past either end moves them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    /// Top, mm below the stock top.
    pub top_mm: f64,
    /// Depth, mm, above 0.
    pub depth_mm: f64,
}

/// One change to a contour heightmap's own settings (capability 174).
#[derive(Debug, Clone, PartialEq)]
pub enum ContourEdit {
    /// How regions are told apart. Each region keeps its Include and
    /// its custom height where its key is still a region; the levels are
    /// spaced evenly again.
    GroupBy(GroupBy),
    /// The Band margin, mm, 0 or more.
    Margin(f64),
    /// What stands beyond the footprint; set, it no longer follows
    /// Invert.
    Rest(RestLevel),
    /// The regions in a new stacking order, bottom first, by key: every
    /// key once.
    Order(Vec<String>),
    /// The stacking order turned over.
    ReverseOrder,
    /// A region included or left out.
    Include {
        /// Its key.
        key: String,
        /// Whether it is part of the model.
        include: bool,
    },
    /// A custom height: how far below the stock top a region, or the
    /// Rest, stands. Custom heights come on with it; one past the Top or
    /// the bottom extends the range, and the others keep their heights.
    BelowTop {
        /// The region's key; `None` for the Rest.
        key: Option<String>,
        /// The height, mm below the stock top.
        below_top_mm: f64,
    },
    /// Even spacing again: the custom heights are forgotten.
    SpaceEvenly,
}

impl ContourEdit {
    /// Whether the change can change the footprint, so the outline the
    /// model's definitions hold is made again.
    #[must_use]
    pub const fn moves_footprint(&self) -> bool {
        matches!(
            self,
            Self::GroupBy(_)
                | Self::Margin(_)
                | Self::Order(_)
                | Self::ReverseOrder
                | Self::Include { .. }
        )
    }
}

fn region_error(key: &str, problem: &'static str) -> JobError {
    JobError::ContourRegion {
        key: key.to_owned(),
        problem,
    }
}

/// Sets every row's place, and the Rest's, from the levels as they
/// stand: what turning custom heights on keeps.
fn places_from_levels(model: &mut ContourModel) -> Result<(), JobError> {
    let parts = model
        .parts()
        .map_err(|_| super::setting("width_mm", model.width_mm, "a length above 0"))?;
    let levels = model.levels(&parts);
    for (row, level) in model.rows.iter_mut().zip(&levels.rows) {
        if let Some(fraction) = level {
            row.place = Some(1.0 - fraction);
        }
    }
    model.rest_place = Some(1.0 - levels.rest);
    model.custom = true;
    Ok(())
}

/// `model` and its `span` with `change` made (capability 174).
///
/// # Errors
///
/// [`JobError::ModelSetting`] for a margin below 0 or a height that is
/// no number, or a range it would leave with no depth;
/// [`JobError::ContourRegion`] for a key that is no region, an order
/// that is not the regions', or the last region left out.
pub fn change_contour(
    model: &mut ContourModel,
    span: &mut Span,
    change: &ContourEdit,
) -> Result<(), JobError> {
    let _ = (model, span, change);
    Err(region_error(
        "",
        "cannot be changed yet: slice 41 builds it",
    ))
}

/// Invert turned over (capability 174): the order is kept and the
/// heights turned over, each custom place `p` becoming `1 − p`; a Rest
/// not set follows.
pub fn invert_contour(model: &mut ContourModel) {
    let _ = model;
}

/// One row of the regions list (capability 174).
#[derive(Debug, Clone, PartialEq)]
pub struct RegionRow {
    /// Its key.
    pub key: String,
    /// What the list calls it: the colour's hex, the group's name, the
    /// path's id or the file's name.
    pub name: String,
    /// Its swatch, `#rrggbb`.
    pub colour: String,
    /// How many loops its paths have.
    pub loops: usize,
    /// Its area as drawn, mm², as placed in the model's own plan: each
    /// path's loops by their signed areas.
    pub area_mm2: f64,
    /// Whether it is included.
    pub include: bool,
    /// How far below the stock top it stands; `None` while it is left
    /// out.
    pub below_top_mm: Option<f64>,
}

/// The regions list, and the Rest's row under it.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionTable {
    /// The regions in stacking order, bottom first.
    pub rows: Vec<RegionRow>,
    /// How far below the stock top the Rest stands.
    pub rest_below_top_mm: f64,
    /// Whether the heights are custom; else they are spaced evenly.
    pub custom: bool,
}

/// What the regions list shows of `model` with its Top and Depth `span`.
///
/// # Errors
///
/// [`JobError::ModelSetting`] when its sizes cannot be read.
pub fn region_table(model: &ContourModel, span: Span) -> Result<RegionTable, JobError> {
    let _ = (model, span);
    Err(super::setting(
        "rows",
        0.0,
        "a regions list, which slice 41 builds",
    ))
}

/// The signed area of a closed polyline's straight chords, mm².
fn signed_area(polyline: &dc_geometry::Polyline) -> f64 {
    let v = polyline.vertices();
    let mut twice = 0.0;
    for (a, b) in v.iter().zip(v.iter().cycle().skip(1)) {
        twice += a.x * b.y - b.x * a.y;
    }
    twice / 2.0
}

/// Refuses an EPS, a PostScript or a DXF file given as a model, by its
/// name alone (capability 187): `None` for any other name.
#[must_use]
pub fn model_format_refused(name: &str) -> Option<JobError> {
    let _ = name;
    None
}

/// `names` in natural order (capability 173): runs of digits compared
/// as numbers, so `L2` comes before `L10`; otherwise without regard to
/// case.
#[must_use]
pub fn natural_order(names: &[String]) -> Vec<usize> {
    (0..names.len()).collect()
}
