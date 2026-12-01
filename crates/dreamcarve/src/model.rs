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
//!
//! The reading, the placing and the edits are the library's, so the app
//! gets the same project; this module reads, prints and writes.

use std::path::Path;
use std::process::ExitCode;

use dc_cam::placed_tabs::place_requests;
use dc_import::ImportWarning;
use dc_import::model::{HeightsFile, MeshFile, ModelFormat, read_heights, read_mesh, sniff};
use dc_job::JobError;
use dc_job::model::{
    HeightmapChoice, MeshChoice, ModelEdit, ModelRow, Placed, SizeAxis, SizeLock, SourceFile, add,
    depths, edit, find_named, instances_of, model_rows, place_heightmap, place_mesh,
};
use dc_project::{Group, MeshUnits, Model, ModelShape, Project, UpAxis};
use dreamcarve_shell::StagedFile;

use crate::cli::{Failure, ModelAddArgs, ModelCommand, ModelOptions, ModelSetArgs, UnitsArg};
use crate::export::load_project;
use crate::output::{errln, outln};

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
    let (file, notes) = if format.is_mesh() {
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
    if width_or_height
        || options.white_at.is_some()
        || options.black_at.is_some()
        || options.invert
        || options.gamma.is_some()
        || options.smoothing.is_some()
    {
        return Err(Failure::usage(
            "--width, --height, --white-at, --black-at, --invert, --gamma and --smoothing apply \
             to a picture of heights only",
        ));
    }
    Ok(MeshChoice {
        name,
        units: units.map(MeshUnits::from),
        up: options.up.map_or(UpAxis::Z, UpAxis::from),
        flipped: options.flip,
    })
}

/// The choices for a heightmap, from the flags: `--width`, `--white-at`
/// and `--black-at` are required (a size and a depth are never guessed),
/// and a flag that belongs to a mesh is a usage error.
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
    let (Some(width_mm), Some(white_at_mm), Some(black_at_mm)) =
        (width, options.white_at, options.black_at)
    else {
        return Err(Failure::usage(
            "a picture of heights needs --width, --white-at and --black-at, in mm: its width on \
             the stock, and how far below the stock top its brightest and its darkest pixel are",
        ));
    };
    let (white_at_mm, black_at_mm) = if options.invert {
        (black_at_mm, white_at_mm)
    } else {
        (white_at_mm, black_at_mm)
    };
    Ok(HeightmapChoice {
        name,
        width_mm,
        height_mm: height,
        white_at_mm,
        black_at_mm,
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
             `--units mm` or `--units inch`",
            path.display()
        )),
        JobError::ModelSetting { .. } => Failure::usage(error),
        other => Failure::error(format!("cannot add {}: {other}", path.display())),
    }
}

/// `model add`.
fn add_model(args: &ModelAddArgs) -> Result<(), Failure> {
    let (raw, _) = load_project(&args.dcv)?;
    let (bytes, source) = dreamcarve_shell::model_source::read(&args.dcv, &args.file)?;
    let file = read_model(&args.file, &bytes)?;
    let (project, warnings) = place_requests(&raw).map_err(Failure::error)?;
    crate::tabs::print_warnings(&warnings);
    let name = args.name.clone().unwrap_or_else(|| model_name(&args.file));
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

/// The models of `file` placed for `project`, as the flags say.
fn place(
    project: &Project,
    file: &ModelFile,
    name: String,
    args: &ModelAddArgs,
    source: &SourceFile,
) -> Result<Placed, Failure> {
    let refused = |error| placement_failure(&args.file, error);
    match file {
        ModelFile::Mesh(mesh) => {
            let sized = args.width.is_some() || args.height.is_some();
            let choice = mesh_choice(name, args.units, sized, &args.options)?;
            place_mesh(project, mesh, &choice, Some(source)).map_err(refused)
        }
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
/// they are several: a line a model, and a note for each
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

/// `model list`: `ID NAME KIND SIZE_MM TOP_MM SOURCE`, one row per
/// model, columns aligned; a model with no source file has `-`.
fn list(dcv: &Path) -> Result<(), Failure> {
    let (project, _) = load_project(dcv)?;
    let rows = model_rows(&project)
        .map_err(|e| Failure::error(format!("cannot list {}: {e}", dcv.display())))?;
    if rows.is_empty() {
        outln!("{} has no models.", dcv.display())?;
        return Ok(());
    }
    let mut table = vec![["ID", "NAME", "KIND", "SIZE_MM", "TOP_MM", "SOURCE"].map(str::to_owned)];
    for row in rows {
        let [x, y, z] = row.size_mm;
        table.push([
            row.id.as_str().to_owned(),
            row.name,
            row.kind.to_owned(),
            format!("{x:.3}x{y:.3}x{z:.3}"),
            row.top_mm
                .map_or_else(|| "-".to_owned(), |top_mm| format!("{top_mm:.3}")),
            row.source.unwrap_or_else(|| "-".to_owned()),
        ]);
    }
    let mut widths = [0_usize; 6];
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
    Ok(())
}

/// `model set`: each flag is one [`ModelEdit`], made in a fixed order
/// (how the model stands, a heightmap's settings, the sizes, the Top,
/// the name), and the project is saved once. A size, the Top and the
/// depths are an instance's: they are set on every instance of the
/// model.
fn set(args: &ModelSetArgs) -> Result<(), Failure> {
    let (raw, _) = load_project(&args.dcv)?;
    let (mut project, warnings) = place_requests(&raw).map_err(Failure::error)?;
    crate::tabs::print_warnings(&warnings);
    let model = find_named(&project, &args.model)
        .map_err(Failure::usage)?
        .clone();
    let instances = instances_of(&project, &model.id);
    let mut edits = model_edits(args, &model.shape);
    let lock = if args.unlock {
        SizeLock::Unlocked
    } else {
        SizeLock::Locked
    };
    for instance in &instances {
        if args.white_at.is_some() || args.black_at.is_some() {
            // One alone keeps the other where it is.
            let now = depths(&project, instance).map_err(Failure::error)?;
            let (white_at_mm, black_at_mm) = match (args.white_at, args.black_at, now) {
                (Some(white), Some(black), _) => (white, black),
                (Some(white), None, Some((_, black))) => (white, black),
                (None, Some(black), Some((white, _))) => (white, black),
                _ => {
                    return Err(Failure::usage(
                        "give both --white-at and --black-at: the model has no depths to keep \
                         one of",
                    ));
                }
            };
            edits.push(ModelEdit::Depths {
                instance: instance.clone(),
                white_at_mm,
                black_at_mm,
            });
        }
    }
    if args.invert {
        edits.push(ModelEdit::Invert);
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
    }
    if let Some(name) = &args.name {
        edits.push(ModelEdit::Rename { name: name.clone() });
    }
    if edits.is_empty() {
        return Err(Failure::usage(if args.unlock {
            "--unlock goes with --size-x, --size-y or --size-z"
        } else {
            "nothing to change: give a property to set (see `dreamcarve model set --help`)"
        }));
    }
    for change in &edits {
        project = edit(&project, &model.id, change).map_err(|error| match error {
            JobError::ModelSetting { .. } | JobError::ModelKind { .. } => Failure::usage(error),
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
/// a mesh stands, and a heightmap's footprint, curve and smoothing. One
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
            ModelShape::Heightmap(_) => (0.0, 0.0),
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
    edits
}
