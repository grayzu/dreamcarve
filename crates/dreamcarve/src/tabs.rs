// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `dreamcarve tabs`: a project's placed tabs (#105, ADR-0005;
//! `docs/specs/phase-2/design.md`, "Placed tabs").
//!
//! - `tabs place <dcv> <op> [--count N | --at d1,d2…]` places tabs on the
//!   outlines a Profile cuts with `dc_cam::placed_tabs`: `--count` with
//!   the phase 2 layout rules, `--at` at distances along each outline;
//!   with neither, the operation's own tab request. It adds to the tabs
//!   already there, and notes an outline that had some; `--replace` first
//!   removes the tabs the operation cuts round, as `tabs clear <dcv> <op>`
//!   does (#293).
//! - `tabs list <dcv>` prints every tab, whether it holds its slug
//!   (#302), and the enabled Profiles that cut round it.
//! - `tabs clear <dcv> [<op> | --tab <id>…]` removes tabs.
//! - `tabs add <dcv> <shape> --at x,y` adds a model's tab in a two-sided
//!   project (capability 163), or a drawn shape's (twins-and-through
//!   capability 237): `Command::AddModelTab` of the window, made by the
//!   same function (`dc_job::sides::add_model_tab`), refused in its
//!   words. `list` lists them after the Profiles' tabs, a drawn shape's
//!   with the bridge it leaves, and `clear` removes them too.
//! - In a two-sided project `tabs place` places the shapes' tabs
//!   ([`place_two_sided`]): a tab there has a thickness, not a height.
//!
//! A command that changes the project first places the tab request of
//! every enabled Profile, so the file it saves holds placed tabs only, and
//! saves through `dc_project::save`, staged and renamed into place.
//! `list` places them in memory only, and says so.

use std::path::Path;
use std::process::ExitCode;

use dc_cam::placed_tabs::{
    Placement, TabSize, along_outline_mm, crossed_by, freed_parts, off_outline_mm, on_holes, place,
    place_on_outlines, place_requests, replace,
};
use dc_cam::{CamError, ShapeRef, Warning};
use dc_project::{
    MODEL_TAB_THICKNESS_MM, MODEL_TAB_WIDTH_MM, ModelTab, Operation, OperationId, PlacedTab,
    Project, TabId, TabPlacement, TabShape, TabSpec,
};

use dreamcarve_shell::StagedFile;

use crate::cli::{Failure, TabsAddArgs, TabsCommand, TabsPlaceArgs};
use crate::export::load_project;
use crate::output::{errln, outln};

/// Tab width when `--width` is not given, mm: `init`'s.
const DEFAULT_WIDTH_MM: f64 = 8.0;
/// Tab top when `--height` is not given, mm above the stock bottom:
/// `init`'s.
const DEFAULT_HEIGHT_MM: f64 = 3.0;

/// Runs `tabs <command>`.
pub fn run(command: &TabsCommand) -> Result<ExitCode, Failure> {
    match command {
        TabsCommand::Place(args) => place_command(args),
        TabsCommand::Add(args) => add_model_tab(args),
        TabsCommand::List { dcv } => list(dcv),
        TabsCommand::Clear { dcv, op, tabs } => clear(dcv, op.as_deref(), tabs),
    }?;
    Ok(ExitCode::SUCCESS)
}

/// The project at `dcv` with every enabled Profile's tab request placed,
/// printing what placing found, with how many requests it placed and the
/// ids of the tabs the file already had. In a two-sided project the
/// tabs a request places are its shapes' (twins-and-through capability
/// 237), each as thick as the request's height.
fn load_placed(dcv: &Path) -> Result<(Project, usize, Vec<TabId>), Failure> {
    let (project, _) = load_project(dcv)?;
    let requests = requests_of(&project);
    let had = project.tabs.iter().map(|t| t.id.clone()).collect();
    let (placed, warnings) = place_requests(&project).map_err(Failure::error)?;
    print_warnings(&warnings);
    let placed = if placed.stock.sides.is_two() {
        placed.tabs_made_two_sided().0
    } else {
        placed
    };
    Ok((placed, requests, had))
}

/// How many enabled Profiles hold a tab request.
fn requests_of(project: &Project) -> usize {
    project
        .operations
        .iter()
        .filter(|op| matches!(op, Operation::Profile(p) if p.enabled && p.tabs.is_some()))
        .count()
}

/// Prints `warnings` as `warning: <code>: <message>` on stderr.
pub(crate) fn print_warnings(warnings: &[Warning]) {
    for w in warnings {
        let message = match w.op() {
            Some(op) => format!("operation `{op}`: {w}"),
            None => w.to_string(),
        };
        errln!("warning: {}: {message}", w.code().as_str());
    }
}

/// Saves `project` to `dcv`.
fn save(dcv: &Path, project: &Project) -> Result<(), Failure> {
    let text = dc_project::save(project).map_err(Failure::error)?;
    Ok(StagedFile::write(dcv, text.as_bytes())?.commit()?)
}

/// `tabs place`.
fn place_command(args: &TabsPlaceArgs) -> Result<(), Failure> {
    let (raw, _) = load_project(&args.dcv)?;
    let op = OperationId::new(args.op.as_str());
    let request = match raw.operations.iter().find(|o| o.id() == &op) {
        Some(Operation::Profile(p)) => p.tabs.clone(),
        Some(other) => {
            return Err(Failure::error(format!(
                "operation `{op}` is a {} operation; only a Profile cuts tabs",
                other.kind()
            )));
        }
        None => {
            return Err(Failure::error(format!(
                "operation `{op}` is not in {}",
                args.dcv.display()
            )));
        }
    };
    if raw.stock.sides.is_two() {
        return place_two_sided(args, &raw, &op, request);
    }
    if args.thickness.is_some() {
        return Err(Failure::usage(
            "--thickness is a two-sided project's tab: with one side a tab has a --height above the stock bottom",
        ));
    }
    // Size, shape and holes belong to the tabs --count or --at places; a
    // request brings its own.
    let generated = args.count.is_some() || args.at.is_some();
    if !generated
        && (args.width.is_some() || args.height.is_some() || args.shape.is_some() || args.on_holes)
    {
        return Err(Failure::usage(
            "--width, --height, --shape and --on-holes need --count or --at",
        ));
    }
    // An enabled Profile's request is placed with every other request,
    // before anything could be removed, so there is nothing to replace
    // it with.
    if !generated && args.replace {
        return Err(Failure::usage("--replace needs --count or --at"));
    }
    let (mut project, warnings) = place_requests(&raw).map_err(Failure::error)?;
    print_warnings(&warnings);
    let size = TabSize {
        width_mm: args.width.unwrap_or(DEFAULT_WIDTH_MM),
        height_mm: args.height.unwrap_or(DEFAULT_HEIGHT_MM),
        shape: args.shape.map_or(TabShape::Rect, Into::into),
    };
    // The tabs --count or --at asks for, on `project`.
    let place_new = |project: &Project| -> Result<Placement, CamError> {
        match (&args.at, args.count) {
            (Some(at_mm), _) => place_on_outlines(project, &op, at_mm, size, args.on_holes),
            (None, None) => Ok(Placement::default()),
            (None, Some(count)) => place(
                project,
                &op,
                &TabSpec {
                    placement: TabPlacement::Count { count },
                    width_mm: size.width_mm,
                    height_mm: size.height_mm,
                    shape: size.shape,
                    on_holes: args.on_holes,
                    avoid_corners: !args.allow_corners,
                },
            ),
        }
    };
    let before = project.clone();
    let freed_before = freed_parts(&project);
    let (removed, placement) = if args.replace {
        let replaced = replace(&project, &op, place_new).map_err(Failure::error)?;
        project = replaced.project;
        (replaced.removed, Some(replaced.placement))
    } else {
        let placement = if generated {
            Some(place_new(&project))
        } else {
            let Some(spec) = request else {
                return Err(Failure::usage(format!(
                    "operation `{op}` has no tab request to place; give --count or --at"
                )));
            };
            // An enabled Profile's request is placed above; a disabled
            // one's only when asked for by name.
            let mut placed = None;
            if let Some(Operation::Profile(p)) =
                project.operations.iter_mut().find(|o| o.id() == &op)
                && p.tabs.take().is_some()
            {
                placed = Some(spec);
            }
            placed.map(|spec| place(&project, &op, &spec))
        };
        let placement = placement.transpose().map_err(Failure::error)?;
        if let Some(placement) = &placement {
            project.tabs.extend(placement.tabs.iter().cloned());
        }
        (Vec::new(), placement)
    };
    if let Some(placement) = &placement {
        print_warnings(&placement.warnings);
    }
    for tab in &removed {
        outln!("Removed {}", describe(&before, tab))?;
    }
    let new: Vec<&PlacedTab> = project
        .tabs
        .iter()
        .filter(|t| !raw.tabs.iter().any(|r| r.id == t.id))
        .collect();
    for tab in &new {
        outln!("Placed {}", describe(&project, tab))?;
    }
    warn_on_holes(&project, &new);
    save(&args.dcv, &project)?;
    if args.replace {
        outln!(
            "{} tab(s) removed and {} placed; {} saved with {} tab(s).",
            removed.len(),
            new.len(),
            args.dcv.display(),
            project.tabs.len()
        )?;
        note_freed(&freed_before, &project)?;
    } else {
        outln!(
            "{} tab(s) placed; {} saved with {} tab(s).",
            new.len(),
            args.dcv.display(),
            project.tabs.len()
        )?;
        if let Some(placement) = &placement {
            note_added(&before, &placement.tabs)?;
        }
    }
    Ok(())
}

/// `tabs place` in a two-sided project (twins-and-through capability
/// 237): the tabs are the shapes', on the outlines the Profile cuts,
/// each `--thickness` thick about the middle of the stock (by default
/// [`dc_project::shape_tab_thickness_mm`]), laid as `--count` or `--at`
/// lay a Profile's tabs and put on the outline
/// ([`dc_job::sides::as_shape_tabs`]); with neither, the Profile's own
/// request, as thick as its height. `--height` is refused: it is a
/// one-sided tab's.
fn place_two_sided(
    args: &TabsPlaceArgs,
    raw: &Project,
    op: &OperationId,
    request: Option<TabSpec>,
) -> Result<(), Failure> {
    if args.height.is_some() {
        return Err(Failure::usage(
            "--height is a one-sided project's tab: in a two-sided project a tab is the shape's, centred in the stock's thickness; give its --thickness",
        ));
    }
    let generated = args.count.is_some() || args.at.is_some();
    if !generated
        && (args.width.is_some()
            || args.thickness.is_some()
            || args.shape.is_some()
            || args.on_holes)
    {
        return Err(Failure::usage(
            "--width, --thickness, --shape and --on-holes need --count or --at",
        ));
    }
    if !generated && args.replace {
        return Err(Failure::usage("--replace needs --count or --at"));
    }
    let (placed, warnings) = place_requests(raw).map_err(Failure::error)?;
    print_warnings(&warnings);
    let mut project = placed.tabs_made_two_sided().0;
    let thickness_mm = args
        .thickness
        .unwrap_or_else(|| dc_project::shape_tab_thickness_mm(&project.stock));
    let size = TabSize {
        width_mm: args.width.unwrap_or(dc_project::SHAPE_TAB_WIDTH_MM),
        height_mm: thickness_mm,
        shape: args.shape.map_or(TabShape::Rect, Into::into),
    };
    let targets: Vec<dc_project::InstanceId> =
        match project.operations.iter().find(|o| o.id() == op) {
            Some(Operation::Profile(p)) => p.targets.clone(),
            _ => Vec::new(),
        };
    let mut removed = Vec::new();
    if args.replace {
        let (gone, kept): (Vec<ModelTab>, Vec<ModelTab>) = project
            .model_tabs
            .drain(..)
            .partition(|t| targets.contains(&t.instance) && raw.is_drawn_shape(&t.instance));
        project.model_tabs = kept;
        removed = gone;
    }
    let (placement, thickness_mm) = match (&args.at, args.count) {
        (Some(at_mm), _) => (
            place_on_outlines(&project, op, at_mm, size, args.on_holes),
            thickness_mm,
        ),
        (None, Some(count)) => (
            place(
                &project,
                op,
                &TabSpec {
                    placement: TabPlacement::Count { count },
                    width_mm: size.width_mm,
                    height_mm: thickness_mm,
                    shape: size.shape,
                    on_holes: args.on_holes,
                    avoid_corners: !args.allow_corners,
                },
            ),
            thickness_mm,
        ),
        (None, None) => {
            let Some(spec) = request else {
                return Err(Failure::usage(format!(
                    "operation `{op}` has no tab request to place; give --count or --at"
                )));
            };
            // An enabled Profile's request is placed above; a disabled
            // one's only when asked for by name.
            let mut asked = None;
            if let Some(Operation::Profile(p)) =
                project.operations.iter_mut().find(|o| o.id() == op)
                && p.tabs.take().is_some()
            {
                asked = Some(spec.clone());
            }
            match asked {
                Some(spec) => (place(&project, op, &spec), spec.height_mm),
                None => (Ok(Placement::default()), spec.height_mm),
            }
        }
    };
    let placement = placement.map_err(Failure::error)?;
    print_warnings(&placement.warnings);
    let new = dc_job::sides::as_shape_tabs(&project, &placement.tabs, thickness_mm);
    project.model_tabs.extend(new.iter().cloned());
    for tab in &removed {
        outln!("Removed {}", describe_shape_tab(raw, tab))?;
    }
    for tab in &new {
        outln!("Placed {}", describe_shape_tab(&project, tab))?;
    }
    save(&args.dcv, &project)?;
    outln!(
        "{} tab(s) placed; {} saved with {} tab(s).",
        new.len(),
        args.dcv.display(),
        project.tab_ids().count()
    )?;
    Ok(())
}

/// One two-sided tab of a drawn shape as `place` shows it.
fn describe_shape_tab(project: &Project, tab: &ModelTab) -> String {
    let name = project
        .instances
        .iter()
        .find(|i| i.id == tab.instance)
        .map_or("?", |i| i.name.as_str());
    format!(
        "`{}` on `{name}` (instance `{}`, profile {}) at {}, {}: {} mm wide, {} mm thick about the middle of the stock, {}",
        tab.id,
        tab.instance,
        tab.profile,
        mm(tab.x_mm),
        mm(tab.y_mm),
        mm(tab.width_mm),
        mm(tab.thickness_mm),
        shape_name(tab.shape)
    )
}

/// Warns `tab_on_hole` once for each of `new` that an enabled Profile of
/// `project` cuts as a hole (#300). Generation does not warn again for a
/// tab placed on the hole with `--on-holes` or a request's `on_holes`,
/// which saves it with `holds_slug: true` (#302), so this is where the
/// user hears that it holds the slug.
fn warn_on_holes(project: &Project, new: &[&PlacedTab]) {
    let mut warnings = Vec::new();
    for op in &project.operations {
        let Operation::Profile(profile) = op else {
            continue;
        };
        if !profile.enabled {
            continue;
        }
        for (tab, shape) in on_holes(project, profile).unwrap_or_default() {
            if new.iter().any(|t| t.id == tab) {
                warnings.push(Warning::TabOnHole {
                    op: profile.id.clone(),
                    tab,
                    shape,
                });
            }
        }
    }
    print_warnings(&warnings);
}

/// Notes each outline that had tabs in `before` and gets more of `added`
/// (#293): `tabs place` adds to them, and `--replace` swaps them instead.
fn note_added(before: &Project, added: &[PlacedTab]) -> Result<(), Failure> {
    let mut outlines: Vec<(&PlacedTab, usize)> = Vec::new();
    for tab in added {
        match outlines
            .iter_mut()
            .find(|(t, _)| t.instance == tab.instance && t.profile == tab.profile)
        {
            Some((_, n)) => *n += 1,
            None => outlines.push((tab, 1)),
        }
    }
    for (tab, more) in outlines {
        let had = before
            .tabs
            .iter()
            .filter(|t| t.instance == tab.instance && t.profile == tab.profile)
            .count();
        if had > 0 {
            outln!(
                "Note: {} already had {had} tab(s); this adds {more} more. To swap them instead, give --replace.",
                outline_name(before, tab)
            )?;
        }
    }
    Ok(())
}

/// Notes each part an enabled Profile of `project` cuts through the stock
/// with no tab, and did not in `before` ([`freed_parts`]).
fn note_freed(before: &[(OperationId, ShapeRef)], project: &Project) -> Result<(), Failure> {
    for (op, shape) in freed_parts(project) {
        if !before.contains(&(op.clone(), shape.clone())) {
            outln!(
                "Note: operation `{op}` now cuts {shape} through the stock with no tab, so the part comes loose on its last pass."
            )?;
        }
    }
    Ok(())
}

/// The outline `tab` is on, as warnings name it.
fn outline_name(project: &Project, tab: &PlacedTab) -> String {
    let name = project
        .instances
        .iter()
        .find(|i| i.id == tab.instance)
        .map_or("?", |i| i.name.as_str());
    ShapeRef {
        instance: tab.instance.clone(),
        instance_name: name.to_owned(),
        profile: tab.profile,
    }
    .to_string()
}

/// One tab as `place` and `list` show it.
fn describe(project: &Project, tab: &PlacedTab) -> String {
    let name = project
        .instances
        .iter()
        .find(|i| i.id == tab.instance)
        .map_or("?", |i| i.name.as_str());
    format!(
        "`{}` on `{name}` (instance `{}`, profile {}) {} mm along it: {} mm wide, top {} mm above the stock bottom, {}",
        tab.id,
        tab.instance,
        tab.profile,
        along_outline_mm(project, tab).map_or_else(|| "?".to_owned(), |(at, _)| mm(at)),
        mm(tab.width_mm),
        mm(tab.height_mm),
        shape_name(tab.shape)
    )
}

/// `value_mm` to 0.001 mm, trailing zeros dropped.
fn mm(value_mm: f64) -> String {
    let text = format!("{value_mm:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// The shape as the file names it.
const fn shape_name(shape: TabShape) -> &'static str {
    match shape {
        TabShape::Rect => "rect",
        TabShape::Smooth => "smooth",
    }
}

/// Whether a tab holds its slug, as `tabs list` shows it (#302): `-` for
/// a format 14 tab, which did not record it.
const fn holds_slug_name(holds_slug: Option<bool>) -> &'static str {
    match holds_slug {
        Some(true) => "yes",
        Some(false) => "no",
        None => "-",
    }
}

/// `tabs list`: a table of every tab, whether it holds its slug, and the
/// enabled Profiles that cut round it.
fn list(dcv: &Path) -> Result<(), Failure> {
    let (project, requests, _) = load_placed(dcv)?;
    if project.tabs.is_empty() {
        if project.model_tabs.is_empty() {
            outln!("{} has no tabs.", dcv.display())?;
        } else {
            list_model_tabs(&project)?;
        }
        return Ok(());
    }
    let crossings: Vec<(&OperationId, Vec<dc_project::TabId>)> = project
        .operations
        .iter()
        .filter_map(|op| match op {
            Operation::Profile(p) if p.enabled => {
                Some((&p.id, crossed_by(&project, p).unwrap_or_default()))
            }
            _ => None,
        })
        .collect();
    let header = [
        "ID",
        "INSTANCE",
        "PROFILE",
        "AT_MM",
        "OFF_MM",
        "X_MM",
        "Y_MM",
        "WIDTH_MM",
        "HEIGHT_MM",
        "SHAPE",
        "HOLDS_SLUG",
        "CUT_BY",
    ]
    .map(str::to_owned);
    let rows: Vec<[String; 12]> = project
        .tabs
        .iter()
        .map(|tab| {
            let cut_by: Vec<&str> = crossings
                .iter()
                .filter(|(_, ids)| ids.contains(&tab.id))
                .map(|(op, _)| op.as_str())
                .collect();
            [
                tab.id.to_string(),
                tab.instance.to_string(),
                tab.profile.to_string(),
                along_outline_mm(&project, tab).map_or_else(|| "-".to_owned(), |(at, _)| mm(at)),
                off_outline_mm(&project, tab).map_or_else(|| "-".to_owned(), mm),
                mm(tab.x_mm),
                mm(tab.y_mm),
                mm(tab.width_mm),
                mm(tab.height_mm),
                shape_name(tab.shape).to_owned(),
                holds_slug_name(tab.holds_slug).to_owned(),
                if cut_by.is_empty() {
                    "-".to_owned()
                } else {
                    cut_by.join(",")
                },
            ]
        })
        .collect();
    let mut widths = header.clone().map(|h| h.chars().count());
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    for row in std::iter::once(&header).chain(&rows) {
        let line: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, &width)| format!("{cell:<width$}"))
            .collect();
        outln!("{}", line.join("  ").trim_end())?;
    }
    if requests > 0 {
        outln!(
            "{requests} operation(s) hold a tab request, listed as the tabs it places; \
             any `tabs` command that saves the project writes them."
        )?;
    }
    if !project.model_tabs.is_empty() {
        outln!()?;
        list_model_tabs(&project)?;
    }
    Ok(())
}

/// Prints `rows` under `header` as a table, each column as wide as its
/// widest cell.
fn print_table<const N: usize>(header: [String; N], rows: &[[String; N]]) -> Result<(), Failure> {
    let mut widths = header.clone().map(|h| h.chars().count());
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    for row in std::iter::once(&header).chain(rows) {
        let line: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, &width)| format!("{cell:<width$}"))
            .collect();
        outln!("{}", line.join("  ").trim_end())?;
    }
    Ok(())
}

/// The model tabs of a two-sided project, as the file holds them: each
/// on an instance's outline `profile`, at a point in the model's own
/// coordinates, with its width and thickness. With a drawn shape's among
/// them (twins-and-through capability 237), each also with its shape and
/// the bridge it leaves once both sides are cut ([`dc_job::tabs::bridge`]).
fn list_model_tabs(project: &Project) -> Result<(), Failure> {
    if project
        .model_tabs
        .iter()
        .any(|tab| project.is_drawn_shape(&tab.instance))
    {
        return list_two_sided_tabs(project);
    }
    outln!("Model tabs:")?;
    let header = [
        "ID",
        "INSTANCE",
        "PROFILE",
        "X_MM",
        "Y_MM",
        "WIDTH_MM",
        "THICKNESS_MM",
    ]
    .map(str::to_owned);
    let rows: Vec<[String; 7]> = project
        .model_tabs
        .iter()
        .map(|tab| {
            [
                tab.id.to_string(),
                tab.instance.to_string(),
                tab.profile.to_string(),
                mm(tab.x_mm),
                mm(tab.y_mm),
                mm(tab.width_mm),
                mm(tab.thickness_mm),
            ]
        })
        .collect();
    print_table(header, &rows)
}

/// The two-sided tabs of a project some of whose are a drawn shape's:
/// the model tabs' columns, then the shape and the bridge each leaves
/// (`-` for a model's, which the surfaces leave about its edge line).
fn list_two_sided_tabs(project: &Project) -> Result<(), Failure> {
    outln!("Two-sided tabs:")?;
    let header = [
        "ID",
        "INSTANCE",
        "PROFILE",
        "X_MM",
        "Y_MM",
        "WIDTH_MM",
        "THICKNESS_MM",
        "SHAPE",
        "BRIDGE_MM",
    ]
    .map(str::to_owned);
    let rows: Vec<[String; 9]> = project
        .model_tabs
        .iter()
        .map(|tab| {
            [
                tab.id.to_string(),
                tab.instance.to_string(),
                tab.profile.to_string(),
                mm(tab.x_mm),
                mm(tab.y_mm),
                mm(tab.width_mm),
                mm(tab.thickness_mm),
                shape_name(tab.shape).to_owned(),
                dc_job::tabs::bridge(project, &tab.id)
                    .map_or_else(|| "-".to_owned(), |b| mm(b.thickness_mm())),
            ]
        })
        .collect();
    print_table(header, &rows)
}

/// `tabs add`: a model's tab, as the Tab tool on a model places it, or
/// a drawn shape's in a two-sided project (twins-and-through capability
/// 237), 8 mm wide and [`dc_project::shape_tab_thickness_mm`] thick
/// unless told.
fn add_model_tab(args: &TabsAddArgs) -> Result<(), Failure> {
    let (project, _, _) = load_placed(&args.dcv)?;
    let instance = project
        .instances
        .iter()
        .find(|i| i.id.as_str() == args.shape)
        .or_else(|| {
            let named: Vec<&dc_project::FeatureInstance> = project
                .instances
                .iter()
                .filter(|i| i.name == args.shape)
                .collect();
            match named.as_slice() {
                [one] => Some(*one),
                _ => None,
            }
        })
        .ok_or_else(|| {
            Failure::usage(format!(
                "{} has no shape `{}` (give its id, or a name only one shape has)",
                args.dcv.display(),
                args.shape
            ))
        })?;
    let drawn = project.is_drawn_shape(&instance.id);
    let (width_mm, thickness_mm) = if drawn {
        (
            dc_project::SHAPE_TAB_WIDTH_MM,
            dc_project::shape_tab_thickness_mm(&project.stock),
        )
    } else {
        (MODEL_TAB_WIDTH_MM, MODEL_TAB_THICKNESS_MM)
    };
    let tab = ModelTab {
        id: dc_job::sides::next_tab_id(&project),
        instance: instance.id.clone(),
        profile: args.profile.unwrap_or(0),
        x_mm: args.at.0,
        y_mm: args.at.1,
        width_mm: args.width.unwrap_or(width_mm),
        thickness_mm: args.thickness.unwrap_or(thickness_mm),
        shape: args.tab_shape.map_or(TabShape::Rect, Into::into),
    };
    let next = dc_job::sides::add_model_tab(&project, &tab).map_err(Failure::error)?;
    save(&args.dcv, &next)?;
    outln!(
        "Added {} tab `{}` on `{}` (instance `{}`, profile {}) at {}, {}: {} mm wide, {} mm thick; {} saved with {} model tab(s).",
        if drawn { "two-sided" } else { "model" },
        tab.id,
        instance.name,
        tab.instance,
        tab.profile,
        mm(tab.x_mm),
        mm(tab.y_mm),
        mm(tab.width_mm),
        mm(tab.thickness_mm),
        args.dcv.display(),
        next.model_tabs.len()
    )?;
    Ok(())
}

/// `tabs clear`: every tab, those the Profile `op` cuts round, or those
/// named in `ids`. Says which parts an enabled Profile then cuts through
/// the stock with no tab that one held before.
fn clear(dcv: &Path, op: Option<&str>, ids: &[String]) -> Result<(), Failure> {
    let (mut project, _, had) = load_placed(dcv)?;
    let before = project.tabs.len() + project.model_tabs.len();
    let freed_before = freed_parts(&project);
    if let Some(op) = op {
        let op = OperationId::new(op);
        let profile = match project.operations.iter().find(|o| o.id() == &op) {
            Some(Operation::Profile(p)) => p.clone(),
            Some(other) => {
                return Err(Failure::error(format!(
                    "operation `{op}` is a {} operation; only a Profile cuts tabs",
                    other.kind()
                )));
            }
            None => {
                return Err(Failure::error(format!(
                    "operation `{op}` is not in {}",
                    dcv.display()
                )));
            }
        };
        let crossed = crossed_by(&project, &profile).map_err(Failure::error)?;
        project.tabs.retain(|t| !crossed.contains(&t.id));
        // A drawn shape's two-sided tabs, which every Profile that cuts
        // its outline leaves (twins-and-through capability 234).
        if project.stock.sides.is_two() {
            let drawn: Vec<bool> = project
                .model_tabs
                .iter()
                .map(|t| project.is_drawn_shape(&t.instance))
                .collect();
            let mut k = 0;
            project.model_tabs.retain(|t| {
                let gone =
                    drawn.get(k).copied().unwrap_or(false) && profile.targets.contains(&t.instance);
                k += 1;
                !gone
            });
        }
    } else if !ids.is_empty() {
        if let Some(missing) = ids
            .iter()
            .find(|id| !project.tab_ids().any(|t| t.as_str() == id.as_str()))
        {
            return Err(Failure::error(format!(
                "tab `{missing}` is not in {}",
                dcv.display()
            )));
        }
        project
            .tabs
            .retain(|t| !ids.iter().any(|id| id.as_str() == t.id.as_str()));
        project
            .model_tabs
            .retain(|t| !ids.iter().any(|id| id.as_str() == t.id.as_str()));
    } else {
        project.tabs.clear();
        project.model_tabs.clear();
    }
    let removed = before - project.tabs.len() - project.model_tabs.len();
    let new: Vec<&PlacedTab> = project
        .tabs
        .iter()
        .filter(|t| !had.contains(&t.id))
        .collect();
    warn_on_holes(&project, &new);
    save(dcv, &project)?;
    outln!(
        "Removed {removed} tab(s); {} saved with {} tab(s).",
        dcv.display(),
        project.tab_ids().count()
    )?;
    note_freed(&freed_before, &project)
}
