// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `dreamcarve model`: a project's models (format 33;
//! `docs/specs/phase-7/design.md`, "Slices → 6"; functional spec,
//! capability 153).
//!
//! - `model add <dcv> <file>` reads a mesh (STL, OBJ, 3MF) or a picture
//!   of heights (PNG, JPEG, TIFF) with `dc_import::model`, places it
//!   with [`dc_job::model::place_mesh`] or
//!   [`dc_job::model::place_heightmap`] (the file's origin at the
//!   stock's bottom-left corner, its top at the stock top), and saves
//!   the project, staged, after placing every enabled Profile's tab
//!   request, as every saving command does. An STL or an OBJ without
//!   `--units` is refused: neither says what its numbers are, and
//!   DreamCarve does not guess a size.
//! - `model list <dcv>` prints a table of the models.
//! - `model set <dcv> <model> …` changes one with
//!   [`dc_job::model::edit`], the function the app's Properties run.
//! - `model update <dcv> [model]` reads again each file that no longer
//!   holds what its models record, works out what that changes
//!   ([`dc_job::model::update`]) and makes the change
//!   ([`dc_job::model::apply_update`], the app's `UpdateModels`): the
//!   models' geometry is replaced, and their placement, scale, turn and
//!   operations stay (functional spec, capability 138). The project is
//!   written once, when every file has read, or not at all. A recorded
//!   path is not trusted (a project can come from anyone): a network or
//!   device path, and a path out of the project's folder, are never
//!   read unasked, and `--from <file>` is the user naming the file.
//! - `model relink <dcv> <model> <file>|--none` points a model at
//!   another file, or at none ([`dc_job::model::relink`]).
//!
//! The reading, the placing and the edits are the library's, so the app
//! gets the same project; this module reads, prints and writes.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dc_cam::placed_tabs::place_requests;
use dc_import::ImportWarning;
use dc_import::model::{HeightsFile, MeshFile, ModelFormat, read_heights, read_mesh, sniff};
use dc_job::JobError;
use dc_job::model::{
    HeightmapChoice, MeshChoice, ModelEdit, ModelRow, NotFollowed, Placed, Reread, SizeAxis,
    SizeLock, SourceFile, SourceState, add, apply_update, edit, find_named, instances_of,
    model_rows, place_added, place_heightmap, place_mesh, relink, relinked, update,
};
use dc_project::{Group, MeshUnits, Model, ModelShape, Project, UpAxis};
use dreamcarve_shell::{StagedFile, model_source};

use crate::cli::{
    Failure, ModelAddArgs, ModelCommand, ModelOptions, ModelRelinkArgs, ModelSetArgs,
    ModelUpdateArgs, SwitchArg, UnitsArg,
};
use crate::export::load_project;
use crate::output::{errln, outln};

mod contour;

/// The curve a heightmap has unless `--gamma` says: linear.
const LINEAR_GAMMA: f64 = 1.0;

/// How many of a file's first bytes say what it is
/// ([`dc_import::model::sniff`] needs 8).
const HEAD_BYTES: usize = 16;

/// Runs `model <command>`.
pub fn run(command: &ModelCommand) -> Result<ExitCode, Failure> {
    match command {
        ModelCommand::Add(args) => add_model(args),
        ModelCommand::List { dcv } => list(dcv),
        ModelCommand::Set(args) => set(args),
        ModelCommand::Update(args) => update_models(args),
        ModelCommand::Relink(args) => relink_model(args),
    }?;
    Ok(ExitCode::SUCCESS)
}

/// The model format `path` names by its extension, or `None` when it is
/// none DreamCarve reads as a model. For `init`, which must know before
/// it reads the file.
pub fn format_by_name(path: &Path) -> Option<ModelFormat> {
    sniff(&path.to_string_lossy(), &[])
}

/// What a model file held, read.
pub enum ModelFile {
    /// A mesh.
    Mesh(MeshFile),
    /// A picture of heights.
    Heights(HeightsFile),
    /// An SVG's filled regions: one file of a contour heightmap.
    Contour(dc_import::contour::ReadRegions),
}

/// Reads `bytes`, the file at `path`, as a model: what it is by its
/// first bytes, else by its name. Each of the reader's notes is printed
/// as `warning: <code>: <message>`.
pub fn read_model(path: &Path, bytes: &[u8]) -> Result<ModelFile, Failure> {
    let head = bytes.get(..HEAD_BYTES).unwrap_or(bytes);
    let format = sniff(&path.to_string_lossy(), head).ok_or_else(|| {
        Failure::usage(format!(
            "{} is not a model DreamCarve reads: a mesh (.stl, .obj, .3mf) or a picture of \
             heights (.png, .jpg, .jpeg, .tif, .tiff)",
            path.display()
        ))
    })?;
    let cannot = |e| Failure::error(format!("cannot import {}: {e}", path.display()));
    let (file, notes) = if format == ModelFormat::Svg {
        let (read, notes) = dc_import::contour::read_regions(bytes, 0).map_err(cannot)?;
        (ModelFile::Contour(read), notes)
    } else if format.is_mesh() {
        let file = read_mesh(bytes, format).map_err(cannot)?;
        let notes = file.notes.clone();
        (ModelFile::Mesh(file), notes)
    } else {
        let file = read_heights(bytes, format).map_err(cannot)?;
        let notes = file.notes.clone();
        (ModelFile::Heights(file), notes)
    };
    print_notes(&notes);
    Ok(file)
}

/// Prints a reader's notes.
fn print_notes(notes: &[ImportWarning]) {
    for note in notes {
        errln!("warning: {}: {note}", note.code());
    }
}

/// The name a model gets: its file's name without the extension.
pub fn model_name(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| "model".to_owned(), |s| s.to_string_lossy().into_owned())
}

/// The choices for a mesh, from the flags. A flag that belongs to a
/// heightmap is a usage error. `units` is `--units`; a file that states
/// its own keeps them.
pub fn mesh_choice(
    name: String,
    units: Option<UnitsArg>,
    width_or_height: bool,
    options: &ModelOptions,
) -> Result<MeshChoice, Failure> {
    refuse_white_and_black(options.white_at, options.black_at)?;
    if width_or_height
        || options.top.is_some()
        || options.depth.is_some()
        || options.invert
        || options.gamma.is_some()
        || options.smoothing.is_some()
    {
        return Err(Failure::usage(
            "--width, --height, --top, --depth, --invert, --gamma and --smoothing apply to a \
             picture of heights only",
        ));
    }
    Ok(MeshChoice {
        name,
        units: units.map(MeshUnits::from),
        up: options.up.map_or(UpAxis::Z, UpAxis::from),
        flipped: options.flip,
    })
}

/// `--white-at` and `--black-at`, replaced by `--top`, `--depth` and
/// `--invert` (the maintainer's decision of 2026-12-09): refused with a
/// message naming the new flags, not taken as aliases, since the two
/// signed depths were what confused.
pub fn refuse_white_and_black(white_at: Option<f64>, black_at: Option<f64>) -> Result<(), Failure> {
    if white_at.is_some() || black_at.is_some() {
        return Err(Failure::usage(
            "--white-at and --black-at are replaced by --top, --depth and --invert: --top is how \
             far the model's highest point is below the stock top (0 is the stock top), --depth \
             how deep the relief is from its highest point to its lowest, and --invert makes \
             white the lowest point",
        ));
    }
    Ok(())
}

/// The choices for a heightmap, from the flags: `--width` and `--depth`
/// are required (a size and a depth are never guessed), `--top` is 0,
/// the stock top, unless given, and a flag that belongs to a mesh is a
/// usage error.
pub fn heightmap_choice(
    name: String,
    width: Option<f64>,
    height: Option<f64>,
    options: &ModelOptions,
) -> Result<HeightmapChoice, Failure> {
    if options.up.is_some() || options.flip {
        return Err(Failure::usage(
            "--up and --flip apply to a mesh (.stl, .obj, .3mf) only",
        ));
    }
    refuse_white_and_black(options.white_at, options.black_at)?;
    let (Some(width_mm), Some(depth_mm)) = (width, options.depth) else {
        return Err(Failure::usage(
            "a picture of heights needs --width and --depth, in mm: its width on the stock, and \
             how deep the relief is from its highest point to its lowest",
        ));
    };
    Ok(HeightmapChoice {
        name,
        width_mm,
        height_mm: height,
        top_mm: options.top.unwrap_or(0.0),
        depth_mm,
        inverted: options.invert,
        gamma: options.gamma.unwrap_or(LINEAR_GAMMA),
        smoothing_px: options.smoothing.unwrap_or(0.0),
    })
}

/// A placing error: a file without units and a setting that cannot be
/// used are the user's arguments (exit 2), anything else exit 1.
pub fn placement_failure(path: &Path, error: JobError) -> Failure {
    match error {
        JobError::ModelUnits => Failure::usage(format!(
            "{} does not say what its units are, and DreamCarve does not guess a size: pass \
             `--units` with `mm`, `cm`, `m`, `inch` or `ft`",
            path.display()
        )),
        JobError::ModelSetting { .. } => Failure::usage(error),
        other => Failure::error(format!("cannot add {}: {other}", path.display())),
    }
}

/// `model add`. An EPS, a PostScript or a DXF file is refused by its
/// name before anything is read (contour heightmap addendum, capability
/// 187); one SVG or several make a contour heightmap.
fn add_model(args: &ModelAddArgs) -> Result<(), Failure> {
    for path in &args.files {
        if let Some(refused) = dc_job::model::model_format_refused(&path.to_string_lossy()) {
            return Err(Failure::usage(refused));
        }
    }
    let Some(first) = args.files.first() else {
        return Err(Failure::usage("name the model's file"));
    };
    let svg = |path: &Path| format_by_name(path) == Some(ModelFormat::Svg);
    if svg(first) || args.files.len() > 1 {
        if !args.files.iter().all(|p| svg(p)) {
            return Err(Failure::usage(
                "several files make one model only as SVGs, one region a file: give each mesh                  or picture to its own `model add`",
            ));
        }
        return add_contour(args, first);
    }
    if contour::any(&args.contour) {
        return Err(Failure::usage(
            "--group, --margin, --rest, --below-top, --leave-out and --reverse apply to an SVG              only",
        ));
    }
    let (raw, _) = load_project(&args.dcv)?;
    let (bytes, source) = dreamcarve_shell::model_source::read(&args.dcv, first)?;
    let file = read_model(first, &bytes)?;
    let (project, warnings) = place_requests(&raw).map_err(Failure::error)?;
    crate::tabs::print_warnings(&warnings);
    let name = args.name.clone().unwrap_or_else(|| model_name(first));
    let placed = place(&project, &file, name, args, &source)?;
    let project = add(&project, &placed).map_err(Failure::error)?;
    let text = dc_project::save(&project).map_err(Failure::error)?;
    StagedFile::write(&args.dcv, text.as_bytes())?.commit()?;
    report_added(
        &project,
        &placed.models,
        placed.group.as_ref(),
        &args.dcv,
        &source,
    )
}

/// `model add` of one SVG or several: a contour heightmap.
fn add_contour(args: &ModelAddArgs, first: &Path) -> Result<(), Failure> {
    let (raw, _) = load_project(&args.dcv)?;
    let (project, warnings) = place_requests(&raw).map_err(Failure::error)?;
    crate::tabs::print_warnings(&warnings);
    let name = args.name.clone().unwrap_or_else(|| model_name(first));
    let (placed, notes) = contour::place(&project, args, name)?;
    for note in notes {
        errln!("warning: {note}");
    }
    let project = add(&project, &placed).map_err(Failure::error)?;
    let text = dc_project::save(&project).map_err(Failure::error)?;
    StagedFile::write(&args.dcv, text.as_bytes())?.commit()?;
    let rows = model_rows(&project).map_err(Failure::error)?;
    for model in &placed.models {
        if let Some(row) = rows.iter().find(|row| row.id == model.id) {
            outln!(
                "Added model {} `{}` to {}: {}, from {} {}.",
                row.id,
                row.name,
                args.dcv.display(),
                describe(row),
                args.files.len(),
                if args.files.len() == 1 {
                    "file"
                } else {
                    "files"
                },
            )?;
        }
    }
    Ok(())
}

/// The models of `file` placed for `project`, as the flags say.
fn place(
    project: &Project,
    file: &ModelFile,
    name: String,
    args: &ModelAddArgs,
    source: &SourceFile,
) -> Result<Placed, Failure> {
    let file_path = args.files.first().map_or(Path::new(""), PathBuf::as_path);
    let refused = |error| placement_failure(file_path, error);
    match file {
        ModelFile::Mesh(mesh) => {
            let sized = args.width.is_some() || args.height.is_some();
            let choice = mesh_choice(name, args.units, sized, &args.options)?;
            place_mesh(project, mesh, &choice, Some(source)).map_err(refused)
        }
        ModelFile::Contour(_) => Err(Failure::usage(
            "an SVG is added as a contour heightmap: name it with `model add` alone",
        )),
        ModelFile::Heights(heights) => {
            if args.units.is_some() {
                return Err(Failure::usage(
                    "--units applies to a mesh (.stl, .obj, .3mf) only: a picture of heights is \
                     sized by --width",
                ));
            }
            let choice = heightmap_choice(name, args.width, args.height, &args.options)?;
            place_heightmap(project, heights, &choice, Some(source)).map_err(refused)
        }
    }
}

/// Prints the `models` a command added to `project`, in `group` when
/// they are several: a line a model, what to do once the thickness is
/// set when the stock has none yet, and a note for each
/// whose overhangs will be cut as walls (functional spec, capability
/// 134).
pub fn report_added(
    project: &Project,
    models: &[Model],
    group: Option<&Group>,
    dcv: &Path,
    source: &SourceFile,
) -> Result<(), Failure> {
    let rows = model_rows(project).map_err(Failure::error)?;
    for model in models {
        let Some(row) = rows.iter().find(|row| row.id == model.id) else {
            return Err(Failure::error(format!("model {} was not added", model.id)));
        };
        outln!(
            "Added model {} `{}` to {}: {}, from {}.",
            row.id,
            row.name,
            dcv.display(),
            describe(row),
            source.path,
        )?;
        // With no thickness the stock top is at its bottom; the window
        // lifts the model when the thickness is set, a hand edit of the
        // file does not.
        if project.stock.thickness_mm.is_none() {
            outln!(
                "The stock has no thickness yet: the model's top is placed at the stock's bottom. \
                 After setting stock.thickness_mm, run `dreamcarve model set {} {} --top 0` to put \
                 it at the stock top.",
                dcv.display(),
                row.id,
            )?;
        }
        let overhangs = model
            .local_mesh()
            .map_err(Failure::error)?
            .is_some_and(|mesh| mesh.has_overhang());
        if overhangs {
            errln!(
                "note: parts of `{}` are hidden from above and will be cut as walls",
                row.name
            );
        }
    }
    if let Some(group) = group {
        outln!(
            "The {} models are in the group `{}`.",
            models.len(),
            group.name
        )?;
    }
    Ok(())
}

/// `mesh, 10.000 × 10.000 × 10.000 mm, top 0.000 mm below the stock
/// top`: a model's kind, its size as placed, and its Top.
fn describe(row: &ModelRow) -> String {
    let [x, y, z] = row.size_mm;
    let top = row.top_mm.map_or_else(String::new, |top_mm| {
        format!(", top {top_mm:.3} mm below the stock top")
    });
    format!("{}, {x:.3} × {y:.3} × {z:.3} mm{top}", row.kind)
}

/// `model list`: `ID NAME KIND SIZE_MM TOP_MM SOURCE STATE`, one row per
/// model, columns aligned. A model with no source file has `-` for
/// both; the state of one that has is what its file holds now against
/// what the model was made from (functional spec, capabilities 136 and
/// 137): `same`, `changed`, `not found` or `unreadable`.
fn list(dcv: &Path) -> Result<(), Failure> {
    let (project, _) = load_project(dcv)?;
    let rows = model_rows(&project)
        .map_err(|e| Failure::error(format!("cannot list {}: {e}", dcv.display())))?;
    if rows.is_empty() {
        outln!("{} has no models.", dcv.display())?;
        return Ok(());
    }
    let states = model_source::probe(&project, Some(&model_source::project_dir(dcv)));
    let mut table =
        vec![["ID", "NAME", "KIND", "SIZE_MM", "TOP_MM", "SOURCE", "STATE"].map(str::to_owned)];
    for row in rows {
        let [x, y, z] = row.size_mm;
        let state =
            states
                .iter()
                .find(|(id, _)| *id == row.id)
                .map_or("-", |(_, state)| match state {
                    SourceState::Same => "same",
                    SourceState::Changed(_) => "changed",
                    SourceState::Missing => "not found",
                    SourceState::Unreadable(_) => "unreadable",
                    SourceState::NotFollowed(why) => why.reason(),
                });
        table.push([
            row.id.as_str().to_owned(),
            row.name,
            row.kind.to_owned(),
            format!("{x:.3}x{y:.3}x{z:.3}"),
            row.top_mm
                .map_or_else(|| "-".to_owned(), |top_mm| format!("{top_mm:.3}")),
            row.source.unwrap_or_else(|| "-".to_owned()),
            state.to_owned(),
        ]);
    }
    let regions = || contour::print_regions(&project);
    let mut widths = [0_usize; 7];
    for cells in &table {
        for (width, cell) in widths.iter_mut().zip(cells) {
            *width = (*width).max(cell.chars().count());
        }
    }
    for cells in &table {
        let line = cells
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:width$}"))
            .collect::<Vec<_>>()
            .join("  ");
        outln!("{}", line.trim_end())?;
    }
    regions()
}

/// The warnings of model files that have changed and not been taken
/// (S27), for `check` and `export`: every source of the project at `dcv`
/// is read once and held to what its models record.
pub fn source_warnings(project: &Project, dcv: &Path) -> Vec<String> {
    let states = model_source::probe(project, Some(&model_source::project_dir(dcv)));
    dc_job::model::source_lines(project, &states)
}

/// `model update`: every file that no longer holds what its models
/// record is read again and taken; with a model named, that model's
/// file alone. Nothing is written unless every file read, and nothing
/// when no file has changed.
fn update_models(args: &ModelUpdateArgs) -> Result<(), Failure> {
    let (raw, _) = load_project(&args.dcv)?;
    let (start, warnings) = place_requests(&raw).map_err(Failure::error)?;
    crate::tabs::print_warnings(&warnings);
    let named = match &args.model {
        Some(name) => Some(find_named(&start, name).map_err(Failure::usage)?),
        None => None,
    };
    let mut paths: Vec<&str> = Vec::new();
    match named {
        Some(model) => match dc_job::model::sources_of(model).as_slice() {
            [_, ..] => {
                for source in dc_job::model::sources_of(model) {
                    paths.push(&source.path);
                }
            }
            [] => {
                return Err(Failure::usage(format!(
                    "model `{}` has no source file to update from: `dreamcarve model relink` \
                     gives it one",
                    model.name
                )));
            }
        },
        None => {
            for source in start.models.iter().flat_map(dc_job::model::sources_of) {
                if !paths.contains(&source.path.as_str()) {
                    paths.push(&source.path);
                }
            }
        }
    }
    let dir = model_source::project_dir(&args.dcv);
    let dcv = args.dcv.display();
    let mut project = start.clone();
    let mut lines = Vec::new();
    let mut added: Vec<(Placed, SourceFile)> = Vec::new();
    for path in paths {
        let from_file = |model: &&Model| {
            dc_job::model::sources_of(model)
                .iter()
                .any(|s| s.path == path)
        };
        let reread = match &args.from {
            // A file the user names is read wherever it is.
            Some(file) => {
                let (bytes, read) = model_source::read(&args.dcv, file)?;
                model_source::Reread::Read {
                    file: file.clone(),
                    bytes,
                    stamp: read.stamp,
                }
            }
            None => model_source::read_recorded(Some(&dir), path),
        };
        let (file, bytes, stamp) = match reread {
            model_source::Reread::Read { file, bytes, stamp } => (file, bytes, stamp),
            model_source::Reread::Missing => {
                if let Some(model) = named {
                    return Err(Failure::error(format!(
                        "cannot update `{}`: {path} was not found",
                        model.name
                    )));
                }
                for model in start.models.iter().filter(from_file) {
                    errln!(
                        "note: {path} was not found: model {} `{}` is left as it is",
                        model.id,
                        model.name
                    );
                }
                continue;
            }
            model_source::Reread::Unreadable(error) => return Err(error.into()),
            model_source::Reread::NotFollowed(why) => {
                let what = match why {
                    NotFollowed::Network => "a network path",
                    NotFollowed::Device => "a device path",
                    NotFollowed::Outside => "outside the project's folder",
                };
                if let Some(model) = named {
                    return Err(Failure::error(format!(
                        "cannot update `{}`: {path} is {what} and is not read unasked; name \
                         the file with `--from <file>`",
                        model.name
                    )));
                }
                for model in start.models.iter().filter(from_file) {
                    errln!(
                        "note: {path} is {what} and is not read unasked: model {} `{}` is \
                         left as it is; `dreamcarve model update {dcv} {} --from <file>` \
                         updates it from a file you name",
                        model.id,
                        model.name,
                        model.id
                    );
                }
                continue;
            }
        };
        // The models that record other bytes than the file holds.
        let stale: Vec<_> = start
            .models
            .iter()
            .filter(from_file)
            .filter(|model| {
                !dc_job::model::sources_of(model)
                    .iter()
                    .any(|s| s.path == path && stamp.is_of(s))
            })
            .map(|model| model.id.clone())
            .collect();
        // A file that has not changed is not read as a model, unless a
        // body it gained earlier is now asked for.
        if stale.is_empty() && !args.add_new {
            continue;
        }
        let reread = match read_model(&file, &bytes)? {
            ModelFile::Mesh(mesh) => Reread::Mesh(mesh),
            ModelFile::Heights(heights) => Reread::Heights(heights),
            ModelFile::Contour(read) => Reread::Contour(read),
        };
        // The file as the user knows it: the one named, else the recorded.
        let shown = args
            .from
            .as_ref()
            .map_or_else(|| path.to_owned(), |file| file.display().to_string());
        let cannot =
            |error: JobError| Failure::error(format!("cannot update from {shown}: {error}"));
        let found = update(&project, path, &reread, stamp).map_err(cannot)?;
        project = apply_update(&project, &found).map_err(cannot)?;
        for model in start.models.iter().filter(from_file) {
            if let Some(change) = found.changes.iter().find(|c| c.id == model.id) {
                lines.push(format!(
                    "Updated model {} `{}` in {dcv} from {shown}: {}.",
                    model.id,
                    model.name,
                    change.line()
                ));
            } else if found.gone.contains(&model.id) {
                let body = model.source.as_ref().map_or(0, |s| u64::from(s.body)) + 1;
                lines.push(format!(
                    "Body {body} of {path} is gone: model {} `{}` is left as it is.",
                    model.id, model.name
                ));
            } else if stale.contains(&model.id) {
                lines.push(format!(
                    "Model {} `{}` in {dcv} is the same in {path}.",
                    model.id, model.name
                ));
            }
        }
        if found.added.is_empty() {
            continue;
        }
        if args.add_new {
            let placed = place_added(&project, &found).map_err(cannot)?;
            project = add(&project, &placed).map_err(cannot)?;
            let source = SourceFile {
                path: path.to_owned(),
                stamp,
            };
            added.push((placed, source));
        } else {
            for body in &found.added {
                lines.push(format!(
                    "{path} has a new body ({}): `--add-new` adds it as a model.",
                    u64::from(body.index) + 1
                ));
            }
        }
    }
    let changed = project != start;
    if changed {
        let text = dc_project::save(&project).map_err(Failure::error)?;
        StagedFile::write(&args.dcv, text.as_bytes())?.commit()?;
    }
    for line in lines {
        outln!("{line}")?;
    }
    for (placed, source) in &added {
        report_added(
            &project,
            &placed.models,
            placed.group.as_ref(),
            &args.dcv,
            source,
        )?;
    }
    if !changed {
        outln!("Nothing to update: no model's file has changed.")?;
    }
    Ok(())
}

/// `model relink`: the model records the file from now on, and keeps
/// the fingerprint of what it was made from, so a file that holds
/// something else is reported as changed until `model update` takes it.
fn relink_model(args: &ModelRelinkArgs) -> Result<(), Failure> {
    let (raw, _) = load_project(&args.dcv)?;
    let (project, warnings) = place_requests(&raw).map_err(Failure::error)?;
    crate::tabs::print_warnings(&warnings);
    let model = find_named(&project, &args.model).map_err(Failure::usage)?;
    let dcv = args.dcv.display();
    let (source, said) = match (&args.file, args.none) {
        (Some(file), false) => {
            let (_, read) = model_source::read(&args.dcv, file)?;
            let source = relinked(model, read.path, read.stamp);
            let mut said = format!(
                "Model {} `{}` in {dcv} is linked to {}.",
                model.id, model.name, source.path
            );
            if !read.stamp.is_of(&source) {
                said.push_str(
                    " The file is not what the model was made from: `dreamcarve model update` \
                     takes it.",
                );
            }
            (Some(source), said)
        }
        (None, true) => (
            None,
            format!(
                "Model {} `{}` in {dcv} is no longer linked to a file.",
                model.id, model.name
            ),
        ),
        _ => {
            return Err(Failure::usage(
                "give the file the model is made from, or `--none` to forget its file",
            ));
        }
    };
    let next = relink(&project, &model.id, source.as_ref()).map_err(Failure::error)?;
    if next != project {
        let text = dc_project::save(&next).map_err(Failure::error)?;
        StagedFile::write(&args.dcv, text.as_bytes())?.commit()?;
    }
    outln!("{said}")?;
    Ok(())
}

/// `model set`: each flag is one [`ModelEdit`], made in a fixed order
/// (how the model stands, a heightmap's settings and Invert, the sizes,
/// the Top, a heightmap's Depth, the name), and the project is saved
/// once. `--centre` is the window's *Centre in thickness*, an edit of
/// each instance after the Depth. A size, the Top and the Depth are an
/// instance's: they are set on every instance of the model.
fn set(args: &ModelSetArgs) -> Result<(), Failure> {
    let (raw, _) = load_project(&args.dcv)?;
    let (mut project, warnings) = place_requests(&raw).map_err(Failure::error)?;
    crate::tabs::print_warnings(&warnings);
    let model = find_named(&project, &args.model)
        .map_err(Failure::usage)?
        .clone();
    let instances = instances_of(&project, &model.id);
    let mut edits = model_edits(args, &model.shape);
    edits.extend(contour::edits(args, &model, instances.first())?);
    let lock = if args.unlock {
        SizeLock::Unlocked
    } else {
        SizeLock::Locked
    };
    refuse_white_and_black(args.white_at, args.black_at)?;
    if let Some(inverted) = args.invert {
        // Invert says which end is white; asked again, it is no change.
        if let ModelShape::Heightmap(heightmap) = &model.shape {
            if heightmap.white_is_high == inverted {
                edits.push(ModelEdit::Invert);
            }
        } else {
            edits.push(ModelEdit::Invert);
        }
    }
    for instance in &instances {
        for (axis, size_mm) in [
            (SizeAxis::X, args.size_x),
            (SizeAxis::Y, args.size_y),
            (SizeAxis::Z, args.size_z),
        ] {
            if let Some(size_mm) = size_mm {
                edits.push(ModelEdit::Size {
                    instance: instance.clone(),
                    axis,
                    size_mm,
                    lock,
                });
            }
        }
        if let Some(top_mm) = args.top {
            edits.push(ModelEdit::Top {
                instance: instance.clone(),
                top_mm,
            });
        }
        if let Some(depth_mm) = args.depth {
            edits.push(ModelEdit::Depth {
                instance: instance.clone(),
                depth_mm,
            });
        }
        if args.centre {
            edits.push(ModelEdit::CentreInThickness {
                instance: instance.clone(),
            });
        }
    }
    if let Some(name) = &args.name {
        edits.push(ModelEdit::Rename { name: name.clone() });
    }
    // `--invert` as the model already is changes nothing, and is no
    // usage error, as `--flip` the way the model stands is not.
    if edits.is_empty() && args.invert.is_none() {
        return Err(Failure::usage(if args.unlock {
            "--unlock goes with --size-x, --size-y or --size-z"
        } else {
            "nothing to change: give a property to set (see `dreamcarve model set --help`)"
        }));
    }
    for change in &edits {
        project = edit(&project, &model.id, change).map_err(|error| match error {
            JobError::ModelSetting { .. }
            | JobError::ModelKind { .. }
            | JobError::ContourRegion { .. }
            | JobError::ModelWithoutSource { .. } => Failure::usage(error),
            other => Failure::error(other),
        })?;
    }
    let text = dc_project::save(&project).map_err(Failure::error)?;
    StagedFile::write(&args.dcv, text.as_bytes())?.commit()?;
    let rows = model_rows(&project).map_err(Failure::error)?;
    let Some(row) = rows.iter().find(|row| row.id == model.id) else {
        return Err(Failure::error(format!("model {} is gone", model.id)));
    };
    outln!(
        "Changed model {} `{}` in {}: {}.",
        row.id,
        row.name,
        args.dcv.display(),
        describe(row)
    )?;
    Ok(())
}

/// The edits of `args` that are the model's own, not an instance's: how
/// a mesh stands, a heightmap's footprint, curve and smoothing, and the
/// Update automatically switch. One
/// turn alone keeps the other.
fn model_edits(args: &ModelSetArgs, shape: &ModelShape) -> Vec<ModelEdit> {
    let mut edits = Vec::new();
    if let Some(units) = args.units {
        edits.push(ModelEdit::Units(units.into()));
    }
    if let Some(up) = args.up {
        edits.push(ModelEdit::Up(up.into()));
    }
    if let Some(flipped) = args.flip {
        edits.push(ModelEdit::Flipped(flipped));
    }
    if args.turn_x.is_some() || args.turn_y.is_some() {
        let (now_x, now_y) = match shape {
            ModelShape::Mesh(mesh) => (mesh.turn_x_deg, mesh.turn_y_deg),
            ModelShape::Heightmap(_) | ModelShape::Contour(_) => (0.0, 0.0),
        };
        edits.push(ModelEdit::Turn {
            x_deg: args.turn_x.unwrap_or(now_x),
            y_deg: args.turn_y.unwrap_or(now_y),
        });
    }
    if args.width.is_some() || args.height.is_some() {
        edits.push(ModelEdit::Footprint {
            width_mm: args.width,
            height_mm: args.height,
        });
    }
    if let Some(gamma) = args.gamma {
        edits.push(ModelEdit::Gamma(gamma));
    }
    if let Some(smoothing_px) = args.smoothing {
        edits.push(ModelEdit::Smoothing { smoothing_px });
    }
    if let Some(follow) = args.follow {
        edits.push(ModelEdit::Follow(follow == SwitchArg::On));
    }
    edits
}
