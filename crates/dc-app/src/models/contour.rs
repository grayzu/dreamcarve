// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the model sheet and Properties show of a contour heightmap
//! (contour heightmap addendum, capabilities 172 to 174 and 180): Group
//! by, Invert's caption, the Band margin, the Rest, a one-line summary,
//! and, behind the *Regions and heights* disclosure, each region with
//! Include, its height below the stock top and its place in the stack.
//! Both read it from a model and its Top and Depth, so they show the
//! same thing; the sheet changes its draft and Properties runs a
//! [`crate::Command::SetModel`] with the same `ContourEdit`.

use dc_job::model::{ContourEdit, Span, region_table};
use dc_project::{ContourModel, GroupBy, RestLevel, Units};

use crate::problems::Problems;
use crate::strings::{StrKey, Strings};
use crate::units;

/// One region's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionShown {
    /// Its key, which a change names it by.
    pub key: String,
    /// Its name: the colour's hex, the group's name, the shape's id or
    /// the file's name.
    pub name: String,
    /// Its swatch, `#rrggbb`.
    pub colour: String,
    /// *2 loops · 1 234.5 mm²*.
    pub facts: String,
    /// Whether it is included.
    pub include: bool,
    /// Its height below the stock top as a field shows it; empty while
    /// it is left out.
    pub below_top: String,
    /// What validation says of it: a level past the stock (S31).
    pub problems: Problems,
}

/// A contour heightmap's rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContourShown {
    /// How regions are told apart.
    pub group_by: GroupBy,
    /// Invert: *Regions go down*.
    pub inverted: bool,
    /// The Band margin, as its field shows it.
    pub margin: String,
    /// The Rest.
    pub rest: RestLevel,
    /// *6 regions, spaced evenly*.
    pub summary: String,
    /// Whether the heights are custom.
    pub custom: bool,
    /// The regions, bottom first.
    pub regions: Vec<RegionShown>,
    /// The Rest's height below the stock top, as a field shows it.
    pub rest_below_top: String,
    /// What validation says of the Rest.
    pub rest_problems: Problems,
    /// What validation says of the rows as a whole: none included, too
    /// many, a hand-edited file's rows that do not match.
    pub problems: Problems,
}

/// One thing validation says of a contour heightmap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// Its words.
    pub message: String,
    /// Whether it is an error.
    pub error: bool,
    /// Whether it is S31's `contour_depth_out_of_stock`, which names its
    /// level: shown at that level's row.
    pub out_of_stock: bool,
}

impl Said {
    /// What validation's `problem` says.
    #[must_use]
    pub fn of(problem: &dc_project::Problem) -> Self {
        Self {
            message: problem.to_string(),
            error: problem.is_error(),
            out_of_stock: matches!(problem, dc_project::Problem::ContourDepthOutOfStock { .. }),
        }
    }
}

/// Every Group by, in the order the control offers them, with its label.
pub const GROUPS: [(GroupBy, StrKey); 4] = [
    (GroupBy::Colour, StrKey::ModelContourGroupColour),
    (GroupBy::Layer, StrKey::ModelContourGroupLayer),
    (GroupBy::Path, StrKey::ModelContourGroupPath),
    (GroupBy::File, StrKey::ModelContourGroupFile),
];

/// Both Rests, in the order the control offers them, with their labels.
pub const RESTS: [(RestLevel, StrKey); 2] = [
    (RestLevel::Bottom, StrKey::ModelContourRestBottom),
    (RestLevel::Top, StrKey::ModelContourRestTop),
];

/// What the rows of `model` are, at its Top and Depth `span`, in
/// `display` units; `problems` is validation's Problems of it, each
/// shown where it is about: a region's at its row, the Rest's at its
/// row, the rest under the list.
#[must_use]
pub fn shown(
    strings: &Strings,
    model: &ContourModel,
    span: Span,
    display: Units,
    problems: &[Said],
) -> Option<ContourShown> {
    let table = region_table(model, span).ok()?;
    let at = |level: &str| {
        let puts = format!("puts {level} at");
        problems
            .iter()
            .filter(|p| p.out_of_stock && p.message.contains(&puts))
            .fold(Problems::none(), |all, p| {
                all.with(Problems::said(strings, dc_job::Tier::Error, &p.message))
            })
    };
    let unit = units::suffix(display);
    let regions = table
        .rows
        .iter()
        .map(|row| RegionShown {
            key: row.key.clone(),
            name: row.name.clone(),
            colour: row.colour.clone(),
            facts: strings.fmt(
                StrKey::ModelContourRegionFacts,
                &[
                    ("loops", &row.loops.to_string()),
                    (
                        "area",
                        &units::summary_text(row.area_mm2 / mm2_per(display), Units::Mm),
                    ),
                    ("unit", unit),
                ],
            ),
            include: row.include,
            below_top: row
                .below_top_mm
                .map_or_else(String::new, |mm| units::field_text(mm, display)),
            problems: at(&format!("region `{}`", row.key)),
        })
        .collect::<Vec<_>>();
    let rows_problems =
        problems
            .iter()
            .filter(|p| !p.out_of_stock)
            .fold(Problems::none(), |all, p| {
                all.with(Problems::said(
                    strings,
                    if p.error {
                        dc_job::Tier::Error
                    } else {
                        dc_job::Tier::Warning
                    },
                    &p.message,
                ))
            });
    let count = regions.len().to_string();
    Some(ContourShown {
        group_by: model.group_by,
        inverted: model.inverted,
        margin: units::field_text(model.margin_mm, display),
        rest: model.rest_level(),
        summary: strings.fmt(
            if table.custom {
                StrKey::ModelContourSummaryCustom
            } else {
                StrKey::ModelContourSummaryEven
            },
            &[("count", &count)],
        ),
        custom: table.custom,
        regions,
        rest_below_top: units::field_text(table.rest_below_top_mm, display),
        rest_problems: at("the rest").with(at("the band")),
        problems: rows_problems,
    })
}

/// Square millimetres a square `display` unit holds.
fn mm2_per(display: Units) -> f64 {
    match display {
        Units::Mm => 1.0,
        Units::Inch => 25.4 * 25.4,
    }
}

/// The change moving the region `key` one place up (`up`) or down the
/// stack of `shown`: `None` at the end it would leave.
#[must_use]
pub fn moved(shown: &ContourShown, key: &str, up: bool) -> Option<ContourEdit> {
    let mut keys: Vec<String> = shown.regions.iter().map(|r| r.key.clone()).collect();
    let at = keys.iter().position(|k| k == key)?;
    let to = if up {
        at.checked_add(1)?
    } else {
        at.checked_sub(1)?
    };
    if to >= keys.len() {
        return None;
    }
    keys.swap(at, to);
    Some(ContourEdit::Order(keys))
}

/// What typing `typed` in the Below top of region `key` (or the Rest's,
/// for `None`) asks.
///
/// # Errors
///
/// [`crate::CommandError::NotAQuantity`] when it is not a length.
pub fn below_top(
    key: Option<&str>,
    typed: &str,
    display: Units,
) -> Result<ContourEdit, crate::CommandError> {
    Ok(ContourEdit::BelowTop {
        key: key.map(str::to_owned),
        below_top_mm: units::parse_length_mm(typed, display)?,
    })
}

/// What typing `typed` in the Band margin asks.
///
/// # Errors
///
/// [`crate::CommandError::NotAQuantity`] when it is not a length.
pub fn margin(typed: &str, display: Units) -> Result<ContourEdit, crate::CommandError> {
    Ok(ContourEdit::Margin(units::parse_length_mm(typed, display)?))
}
