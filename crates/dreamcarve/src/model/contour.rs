// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `model add`, `list` and `set` for a contour heightmap (contour
//! heightmap addendum, capability 181): one SVG or several, one region a
//! file, read by `dc_import::contour::read_regions` and placed and
//! changed by `dc_job::model`'s functions, the window's.

use std::path::Path;

use dc_import::contour::read_regions;
use dc_job::model::{
    ContourChoice, ContourEdit, ContourFile, ModelEdit, Placed, SourceFile, Span, change_contour,
    contour_model, natural_order, place_contour_model, region_table,
};
use dc_project::{ContourModel, Model, ModelShape, Project, Units};

use crate::cli::{ContourOptions, Failure, ModelAddArgs, ModelSetArgs};
use crate::output::outln;

/// The Depth a contour heightmap gets unless `--depth` says (capability
/// 174): 6 mm, 1/4 in in an inch project, or half the stock's thickness
/// if that is less.
fn default_depth_mm(project: &Project) -> f64 {
    let depth_mm = match project.display_units {
        Units::Mm => 6.0,
        Units::Inch => 6.35,
    };
    project
        .stock
        .thickness_mm
        .map_or(depth_mm, |t| depth_mm.min(t / 2.0))
}

/// Whether `options` say anything only an SVG takes.
pub fn any(options: &ContourOptions) -> bool {
    options.group.is_some()
        || options.margin.is_some()
        || options.rest.is_some()
        || options.below_top.is_some()
        || options.leave_out.is_some()
        || options.reverse
}

/// `text`, a comma-separated list, each item read by `read`.
fn list<T>(text: &str, flag: &str, read: impl Fn(&str) -> Option<T>) -> Result<Vec<T>, Failure> {
    text.split(',')
        .map(|item| {
            read(item.trim()).ok_or_else(|| {
                Failure::usage(format!(
                    "{flag}: `{}` is not one of its values",
                    item.trim()
                ))
            })
        })
        .collect()
}

/// The contour heightmap of the SVG `paths`, read and placed for
/// `project` as the flags say, in natural file-name order.
///
/// # Errors
///
/// A usage error for a flag a contour heightmap does not take or a value
/// that cannot be used; the reader's refusal of a file, named.
pub fn place(
    project: &Project,
    args: &ModelAddArgs,
    name: String,
) -> Result<(Placed, Vec<String>, SourceFile), Failure> {
    let options = &args.options;
    if args.units.is_some() || options.up.is_some() || options.flip {
        return Err(Failure::usage(
            "--units, --up and --flip apply to a mesh only: an SVG is sized by its page and \
             --width",
        ));
    }
    if options.gamma.is_some() || options.smoothing.is_some() || args.height.is_some() {
        return Err(Failure::usage(
            "--gamma, --smoothing and --height apply to a picture of heights only: an SVG keeps \
             its page's proportions, sized by --width",
        ));
    }
    super::refuse_white_and_black(options.white_at, options.black_at)?;
    let names: Vec<String> = args.files.iter().map(|p| file_name(p)).collect();
    let mut files = Vec::with_capacity(args.files.len());
    let mut noted = Vec::new();
    for (index, at) in natural_order(&names).into_iter().enumerate() {
        let (Some(path), Some(name)) = (args.files.get(at), names.get(at)) else {
            continue;
        };
        let (bytes, source) = dreamcarve_shell::model_source::read(&args.dcv, path)?;
        let file = u32::try_from(index).unwrap_or(u32::MAX);
        let (read, warnings) = read_regions(&bytes, file)
            .map_err(|e| Failure::error(format!("cannot import {}: {e}", path.display())))?;
        for warning in warnings {
            noted.push(format!("{}: {}: {warning}", warning.code(), path.display()));
        }
        files.push(ContourFile {
            name: name.clone(),
            read,
            source: Some(source),
        });
    }
    let contour = &args.contour;
    let choice = ContourChoice {
        name: name.clone(),
        group_by: contour.group.map(Into::into),
        top_mm: options.top.unwrap_or(0.0),
        depth_mm: options.depth.unwrap_or_else(|| default_depth_mm(project)),
        inverted: options.invert,
        margin_mm: contour.margin.unwrap_or(0.0),
        rest: contour.rest.map(Into::into),
        width_mm: args.width,
    };
    let refused = |e: dc_job::JobError| Failure::usage(e);
    let mut model = contour_model(&files, &choice).map_err(refused)?;
    let mut span = Span {
        top_mm: choice.top_mm,
        depth_mm: choice.depth_mm,
    };
    if contour.reverse {
        change_contour(&mut model, &mut span, &ContourEdit::ReverseOrder).map_err(refused)?;
    }
    if let Some(text) = &contour.leave_out {
        let places = list(text, "--leave-out", |s| s.parse::<usize>().ok())?;
        for place in places {
            let key = row_key(&model, place)?;
            change_contour(
                &mut model,
                &mut span,
                &ContourEdit::Include {
                    key,
                    include: false,
                },
            )
            .map_err(refused)?;
        }
    }
    if let Some(text) = &contour.below_top {
        let heights = list(text, "--below-top", |s| {
            s.parse::<f64>().ok().filter(|v| v.is_finite())
        })?;
        let included: Vec<String> = model
            .rows
            .iter()
            .filter(|r| r.include)
            .map(|r| r.key.clone())
            .collect();
        if heights.len() != included.len() + 1 {
            return Err(Failure::usage(format!(
                "--below-top takes {} heights: one for each of the {} included regions, bottom \
                 first, then the Rest's",
                included.len() + 1,
                included.len()
            )));
        }
        // Set from the Top down, so the range is the heights' own.
        let keyed: Vec<(Option<String>, f64)> = included
            .into_iter()
            .map(Some)
            .chain(std::iter::once(None))
            .zip(heights)
            .collect();
        for (key, below_top_mm) in keyed {
            change_contour(
                &mut model,
                &mut span,
                &ContourEdit::BelowTop { key, below_top_mm },
            )
            .map_err(refused)?;
        }
    }
    let source = files
        .first()
        .and_then(|f| f.source.clone())
        .ok_or_else(|| Failure::usage("name the model's file"))?;
    let placed =
        place_contour_model(project, &name, Some(&source), model, span).map_err(refused)?;
    Ok((placed, noted, source))
}

/// The file's name, as its region's key and the model's list show it.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// The key of the region at `place` (1 the bottom) in `model`'s stack.
fn row_key(model: &ContourModel, place: usize) -> Result<String, Failure> {
    place
        .checked_sub(1)
        .and_then(|k| model.rows.get(k))
        .map(|r| r.key.clone())
        .ok_or_else(|| {
            Failure::usage(format!(
                "there is no region {place}: the model has {} regions, numbered from 1 at the \
                 bottom of the stack as `model list` shows them",
                model.rows.len()
            ))
        })
}

/// The edits `model set`'s contour flags ask of `model`, for its
/// instance `instance`.
///
/// # Errors
///
/// A usage error for a contour flag on another kind of model, or a
/// region that is not there.
pub fn edits(
    args: &ModelSetArgs,
    model: &Model,
    instance: Option<&dc_project::InstanceId>,
) -> Result<Vec<ModelEdit>, Failure> {
    let asked = args.group.is_some()
        || args.margin.is_some()
        || args.rest.is_some()
        || args.reverse
        || args.space_evenly
        || args.region.is_some();
    let ModelShape::Contour(contour) = &model.shape else {
        if asked {
            return Err(Failure::usage(
                "--group, --margin, --rest, --reverse, --space-evenly and --region apply to a \
                 contour heightmap only",
            ));
        }
        return Ok(Vec::new());
    };
    if !asked {
        return Ok(Vec::new());
    }
    let Some(instance) = instance else {
        return Err(Failure::usage(format!(
            "model `{}` is not placed: nothing to read its heights against",
            model.name
        )));
    };
    let mut changes = Vec::new();
    if let Some(group) = args.group {
        changes.push(ContourEdit::GroupBy(group.into()));
    }
    if let Some(margin_mm) = args.margin {
        changes.push(ContourEdit::Margin(margin_mm));
    }
    if let Some(rest) = args.rest {
        changes.push(ContourEdit::Rest(rest.into()));
    }
    if args.reverse {
        changes.push(ContourEdit::ReverseOrder);
    }
    if args.space_evenly {
        changes.push(ContourEdit::SpaceEvenly);
    }
    if let Some(region) = &args.region {
        let key = if region.eq_ignore_ascii_case("rest") {
            None
        } else {
            let place = region.parse::<usize>().map_err(|_| {
                Failure::usage(format!(
                    "--region: `{region}` is not a region's number or `rest`"
                ))
            })?;
            Some(row_key(contour, place)?)
        };
        if let Some(below_top_mm) = args.below_top {
            changes.push(ContourEdit::BelowTop {
                key: key.clone(),
                below_top_mm,
            });
        }
        if args.include || args.exclude {
            let Some(key) = key else {
                return Err(Failure::usage(
                    "--include and --exclude are for a region, not the Rest",
                ));
            };
            changes.push(ContourEdit::Include {
                key,
                include: args.include,
            });
        }
        if args.below_top.is_none() && !args.include && !args.exclude {
            return Err(Failure::usage(
                "--region goes with --below-top, --include or --exclude",
            ));
        }
    }
    Ok(changes
        .into_iter()
        .map(|change| ModelEdit::Contour {
            instance: instance.clone(),
            change,
        })
        .collect())
}

/// `model list`'s regions table of each contour heightmap of `project`:
/// `N KEY NAME INCLUDE BELOW_TOP_MM`, the Rest's row last, under a line
/// that says whether the spacing is even or custom.
///
/// # Errors
///
/// A write that fails.
pub fn print_regions(project: &Project) -> Result<(), Failure> {
    for model in &project.models {
        let ModelShape::Contour(contour) = &model.shape else {
            continue;
        };
        let instances = dc_job::model::instances_of(project, &model.id);
        let span = instances
            .first()
            .and_then(|i| project.instances.iter().find(|x| x.id == *i))
            .and_then(|i| Some((i.z_top_mm?, i.z_bottom_mm?)))
            .map_or(
                Span {
                    top_mm: 0.0,
                    depth_mm: 1.0,
                },
                |(top, bottom)| Span {
                    top_mm: project.stock.thickness_mm.unwrap_or(0.0) - top,
                    depth_mm: top - bottom,
                },
            );
        let table = region_table(contour, span).map_err(Failure::error)?;
        outln!(
            "\nRegions of {} `{}` (by {}, {}):",
            model.id,
            model.name,
            contour.group_by.tag(),
            if table.custom {
                "custom heights"
            } else {
                "spaced evenly"
            }
        )?;
        let mut rows = vec![["N", "KEY", "NAME", "INCLUDE", "BELOW_TOP_MM"].map(str::to_owned)];
        for (k, row) in table.rows.iter().enumerate() {
            rows.push([
                (k + 1).to_string(),
                row.key.clone(),
                row.name.clone(),
                if row.include { "yes" } else { "no" }.to_owned(),
                row.below_top_mm
                    .map_or_else(|| "-".to_owned(), |mm| format!("{mm:.3}")),
            ]);
        }
        rows.push([
            "rest".to_owned(),
            "-".to_owned(),
            "Rest of the stock".to_owned(),
            "-".to_owned(),
            format!("{:.3}", table.rest_below_top_mm),
        ]);
        let mut widths = [0_usize; 5];
        for cells in &rows {
            for (width, cell) in widths.iter_mut().zip(cells) {
                *width = (*width).max(cell.chars().count());
            }
        }
        for cells in &rows {
            let line = cells
                .iter()
                .zip(widths)
                .map(|(cell, width)| format!("{cell:width$}"))
                .collect::<Vec<_>>()
                .join("  ");
            outln!("{}", line.trim_end())?;
        }
    }
    Ok(())
}
