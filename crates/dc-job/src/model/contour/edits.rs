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
    match change {
        ContourEdit::GroupBy(group_by) => {
            let before = std::mem::take(&mut model.rows);
            model.group_by = *group_by;
            model.rows = ContourModel::fresh_rows(&model.groups())
                .into_iter()
                .map(|fresh| {
                    before
                        .iter()
                        .find(|r| r.key == fresh.key)
                        .cloned()
                        .unwrap_or(fresh)
                })
                .collect();
            if !model.rows.iter().any(|r| r.include) {
                for row in &mut model.rows {
                    row.include = true;
                }
            }
            model.custom = false;
        }
        ContourEdit::Margin(margin_mm) => {
            if !(margin_mm.is_finite() && *margin_mm >= 0.0) {
                return Err(super::setting("margin_mm", *margin_mm, "0 or more"));
            }
            model.margin_mm = dc_project::round_length_mm(*margin_mm);
        }
        ContourEdit::Rest(rest) => {
            model.rest = Some(*rest);
            if model.custom {
                model.rest_place = Some(match rest {
                    RestLevel::Bottom => 1.0,
                    RestLevel::Top => 0.0,
                });
            }
        }
        ContourEdit::Order(keys) => {
            let mut rows = Vec::with_capacity(model.rows.len());
            for key in keys {
                let row = model
                    .rows
                    .iter()
                    .find(|r| r.key == *key)
                    .ok_or_else(|| region_error(key, "is not a region of this model"))?;
                if rows.iter().any(|r: &HeightRow| r.key == *key) {
                    return Err(region_error(key, "is named twice in the order"));
                }
                rows.push(row.clone());
            }
            if rows.len() != model.rows.len() {
                return Err(region_error(
                    &keys.join(", "),
                    "is not every region of this model, each once",
                ));
            }
            model.rows = rows;
        }
        ContourEdit::ReverseOrder => model.rows.reverse(),
        ContourEdit::Include { key, include } => {
            let at = model
                .rows
                .iter()
                .position(|r| r.key == *key)
                .ok_or_else(|| region_error(key, "is not a region of this model"))?;
            if !include
                && model
                    .rows
                    .iter()
                    .enumerate()
                    .all(|(k, r)| k == at || !r.include)
            {
                return Err(region_error(
                    key,
                    "is the last region included: a model needs one",
                ));
            }
            // A region included under custom heights with no height of
            // its own comes in at the height of the one beneath it.
            if *include && model.custom && model.rows.get(at).is_some_and(|r| r.place.is_none()) {
                let beneath = model
                    .rows
                    .get(..at)
                    .unwrap_or_default()
                    .iter()
                    .rev()
                    .find(|r| r.include)
                    .and_then(|r| r.place)
                    .unwrap_or(1.0);
                if let Some(row) = model.rows.get_mut(at) {
                    row.place = Some(beneath);
                }
            }
            if let Some(row) = model.rows.get_mut(at) {
                row.include = *include;
            }
        }
        ContourEdit::BelowTop { key, below_top_mm } => {
            if !below_top_mm.is_finite() {
                return Err(super::setting(
                    "below_top_mm",
                    *below_top_mm,
                    "a depth in mm",
                ));
            }
            let at = match key {
                Some(key) => Some(
                    model
                        .rows
                        .iter()
                        .position(|r| r.key == *key)
                        .ok_or_else(|| region_error(key, "is not a region of this model"))?,
                ),
                None => None,
            };
            if !model.custom {
                places_from_levels(model)?;
            }
            // Each place as a height below the stock top, the new one
            // with them; then the range round them all.
            let height = |place: f64| span.top_mm + place * span.depth_mm;
            let mut heights: Vec<Option<f64>> =
                model.rows.iter().map(|r| r.place.map(height)).collect();
            let mut rest = model.rest_place.map(height);
            match at.and_then(|k| heights.get_mut(k)) {
                Some(slot) => *slot = Some(*below_top_mm),
                None => rest = Some(*below_top_mm),
            }
            let all = heights.iter().flatten().chain(rest.iter());
            let (low, high) = all.fold((span.top_mm, span.top_mm + span.depth_mm), |(t, b), h| {
                (t.min(*h), b.max(*h))
            });
            let depth_mm = high - low;
            if !(depth_mm.is_finite() && depth_mm > 0.0) {
                return Err(super::setting("depth_mm", depth_mm, "above 0"));
            }
            let place = |h: f64| (h - low) / depth_mm;
            for (row, h) in model.rows.iter_mut().zip(&heights) {
                row.place = h.map(place);
            }
            model.rest_place = rest.map(place);
            span.top_mm = low;
            span.depth_mm = depth_mm;
        }
        ContourEdit::SpaceEvenly => {
            model.custom = false;
            for row in &mut model.rows {
                row.place = None;
            }
            model.rest_place = None;
        }
    }
    Ok(())
}

/// Invert turned over (capability 174): the order is kept and the
/// heights turned over, each custom place `p` becoming `1 − p`; a Rest
/// not set follows.
pub fn invert_contour(model: &mut ContourModel) {
    model.inverted = !model.inverted;
    for row in &mut model.rows {
        row.place = row.place.map(|p| 1.0 - p);
    }
    model.rest_place = model.rest_place.map(|p| 1.0 - p);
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
    let parts = model
        .parts()
        .map_err(|_| super::setting("width_mm", model.width_mm, "a length above 0"))?;
    let levels = model.levels(&parts);
    let below =
        |fraction: f64| dc_project::round_length_mm(span.top_mm + (1.0 - fraction) * span.depth_mm);
    let groups = model.groups();
    let paths = model.drawing.paths();
    let scale = (model.width_mm / model.drawing.page_width_mm())
        * (model.height_mm / model.drawing.page_height_mm());
    let rows = model
        .rows
        .iter()
        .zip(&levels.rows)
        .map(|(row, level)| {
            let group = groups.iter().find(|g| g.key == row.key);
            let (loops, area) = group.map_or((0, 0.0), |g| {
                g.paths
                    .iter()
                    .filter_map(|&k| paths.get(k))
                    .fold((0, 0.0), |(n, a), path| {
                        let signed: f64 = path.loops.iter().map(signed_area).sum();
                        (n + path.loops.len(), a + signed.abs())
                    })
            });
            RegionRow {
                key: row.key.clone(),
                name: group.map_or_else(|| row.key.clone(), |g| g.name.clone()),
                colour: group.map_or_else(|| "#000000".to_owned(), |g| g.colour.clone()),
                loops,
                area_mm2: area * scale,
                include: row.include,
                below_top_mm: level.map(below),
            }
        })
        .collect();
    Ok(RegionTable {
        rows,
        rest_below_top_mm: below(levels.rest),
        custom: model.custom,
    })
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
    let (stem, extension) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    let (format, drawing) = match extension.to_ascii_lowercase().as_str() {
        "eps" => ("an EPS file", ""),
        "ps" => ("a PostScript file", ""),
        "dxf" => (
            "a DXF file",
            " As a drawing, File ▸ Add Drawing to Project… reads it as shapes.",
        ),
        _ => return None,
    };
    Some(JobError::ModelFormatRefused {
        name: name.to_owned(),
        format,
        drawing,
    })
}

/// `names` in natural order (capability 173): runs of digits compared
/// as numbers, so `L2` comes before `L10`; otherwise without regard to
/// case.
#[must_use]
pub fn natural_order(names: &[String]) -> Vec<usize> {
    fn pieces(name: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in name.chars() {
            let digit = c.is_ascii_digit();
            match out.last_mut() {
                Some((d, run)) if *d == digit => run.push(c),
                _ => out.push((digit, c.to_string())),
            }
        }
        out
    }
    let split: Vec<Vec<(bool, String)>> = names.iter().map(|n| pieces(n)).collect();
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|&a, &b| {
        let (Some(pa), Some(pb)) = (split.get(a), split.get(b)) else {
            return a.cmp(&b);
        };
        for (x, y) in pa.iter().zip(pb) {
            let ord = match (x.0, y.0) {
                (true, true) => {
                    let (tx, ty) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
                    tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty))
                }
                _ => x.1.to_lowercase().cmp(&y.1.to_lowercase()),
            };
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        pa.len()
            .cmp(&pb.len())
            .then_with(|| names.get(a).cmp(&names.get(b)))
    });
    order
}
