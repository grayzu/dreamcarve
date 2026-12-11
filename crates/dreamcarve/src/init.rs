// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `dreamcarve init <svg|dxf>`: imports the drawing with `dc-import` and
//! writes a `.dcv` project with the defaults of `docs/specs/phase-1/design.md`,
//! "CLI (dreamcarve)", which [`dc_job::project_from::drawing`] builds:
//! stock = drawing bounds plus a 10 mm margin on each side; origin
//! bottom-left at the stock top; one placeholder tool "Set me" (6.35 mm, 2
//! flutes, no feeds or step-down); one outside climb Profile of every
//! closed shape, safe Z 5 mm, asking for four 8 × 3 mm rectangular tabs on
//! each part it cuts and none on its holes: a tab request, cut as the tabs
//! it places, which `dreamcarve tabs` writes as placed tabs (#105,
//! ADR-0005). The format is the file's extension; a DXF takes the DXF-only
//! `--units` override, `--join-tolerance` and `--layer`
//! (`docs/specs/phase-2/design.md`, "CLI additions").
//!
//! The stock thickness, the Profile depth, the feeds, the spindle speed and
//! the step-down are left unset (`null`), so `export` refuses the project
//! until the user fills them in (S3, #64, #98): `init` cannot know the
//! material or the machine. `init` lists each of them as
//! `coaster.dcv:line:column: …`, a link an editor or terminal opens at the
//! `null` to replace (#76).
//!
//! On a picture (`.png`, `.jpg`, `.jpeg`; format 27, #645) `init` takes
//! exactly one of `--width` and `--height` and writes the project
//! [`dc_job::project_from::picture`] builds: the picture as bitmap `b1`
//! with the drawing's margin round it, a 60° V-bit and one Photo V-Carve,
//! the thickness, the maximum depth and the feeds unset.
//!
//! On a model (phase 7 functional spec, capabilities 128 and 153): a mesh
//! (`.stl`, `.obj`, `.3mf`), a TIFF of heights, or a PNG or JPEG given
//! `--depth`, `init` writes the project
//! [`dc_job::project_from::mesh`] or [`dc_job::project_from::heightmap`]
//! builds, as the app's *New from model…* does: the stock sized round the
//! model with the drawing's margin, its thickness taken from the model,
//! no tool and no operation. For an STL or an OBJ `--units` is required:
//! neither says what its numbers are.

use std::path::Path;
use std::process::ExitCode;

use crate::cli::{Failure, InitArgs, UnitsArg, lookup_post, output_exists, read_file, write_new};
use crate::config;
use crate::image::{import_picture, picture_format, picture_name, picture_size, placement_failure};
use crate::model::{self, ModelFile};
use crate::output::{errln, outln};
use dc_import::model::ModelFormat;
use dc_import::{
    DxfImportOptions, DxfUnits, ImportError, ImportWarning, JOIN_TOLERANCE_DEFAULT_MM,
    SvgImportOptions, import_dxf, import_svg,
};
use dc_job::JobError;
use dc_job::checks;
use dc_job::import::Drawing;
use dc_job::project_from;
use dc_project::{Project, SourceMap, validate};

/// Runs `init`.
pub fn run(args: &InitArgs) -> Result<ExitCode, Failure> {
    let mut post = lookup_post(&args.post)?;
    // The user's configured defaults (`tool_change_mode`) go on top of the
    // definition's, before anything is written (capability 19).
    config::seed_post(&mut post)?;
    let is_dxf = args
        .drawing
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dxf"));
    if !is_dxf && (args.join_tolerance.is_some() || !args.layers.is_empty()) {
        return Err(Failure::usage(
            "--join-tolerance and --layer apply to DXF drawings only",
        ));
    }
    if is_model(args) {
        return init_model(args, post);
    }
    // A drawing and a picture are in millimetres or inches.
    let project_units = args.units.map(UnitsArg::of_project).transpose()?;
    let options = &args.model;
    model::refuse_white_and_black(options.white_at, options.black_at)?;
    if options.up.is_some()
        || options.flip
        || options.top.is_some()
        || options.depth.is_some()
        || options.invert
        || options.gamma.is_some()
        || options.smoothing.is_some()
    {
        return Err(Failure::usage(
            "--up, --flip, --top, --depth, --invert, --gamma and --smoothing apply to models \
             only: a mesh (.stl, .obj, .3mf) or a picture of heights",
        ));
    }
    let picture = picture_format(&args.drawing);
    let size = match picture {
        Some(_) => Some(picture_size(args.width, args.height)?),
        None if args.width.is_some() || args.height.is_some() => {
            return Err(Failure::usage(
                "--width and --height apply to pictures (.png, .jpg, .jpeg) only",
            ));
        }
        None => None,
    };
    let output = args
        .output
        .clone()
        .unwrap_or_else(|| args.drawing.with_extension("dcv"));
    if output.exists() {
        // The .dcv is where the user's edits live; never overwrite one.
        // Said here before the drawing is imported; what keeps the
        // promise is `write_new`, which will not replace a file that
        // appears after this check.
        return Err(output_exists(&output));
    }
    if let (Some(format), Some(size)) = (picture, size) {
        let pixels = import_picture(&args.drawing, format)?;
        outln!(
            "Imported a {} × {} px picture from {}.",
            pixels.width_px,
            pixels.height_px,
            args.drawing.display()
        )?;
        let display_units = project_units.unwrap_or(dc_project::Units::Mm);
        let project = project_from::picture(
            &picture_name(&args.drawing),
            &pixels,
            size,
            post,
            display_units,
            true,
        )
        .map_err(placement_failure)?;
        let text = dc_project::save(&project).map_err(Failure::error)?;
        write_new(&output, text.as_bytes())?;
        report_picture(&project, &output, &text)?;
        return Ok(ExitCode::SUCCESS);
    }

    let bytes = read_file(&args.drawing)?;
    let (import, warnings) = if is_dxf {
        import_dxf_drawing(args, &bytes)?
    } else {
        import_svg_drawing(args, &bytes)?
    };
    if is_dxf {
        // A DXF's warnings print as they always did; the checks need an
        // SVG's paint and paths.
        for warning in &warnings {
            errln!("warning: {warning}");
        }
    } else {
        print_svg_warnings(&warnings, &bytes)?;
    }

    let name = project_name(&args.drawing);
    // `--units` when given; else a DXF's own, from `$INSUNITS`, so a
    // drawing made in inches is a project in inches; else millimetres.
    let declared = match &import {
        Drawing::Dxf(dxf) => dxf.units.map(DxfUnits::display_units),
        Drawing::Svg(_) => None,
    };
    let display_units = project_units.or(declared).unwrap_or(dc_project::Units::Mm);
    let project =
        project_from::drawing(&name, import, post, display_units, true).map_err(|e| match e {
            JobError::NoShapes => Failure::error(format!(
                "{} contains no shapes to import",
                args.drawing.display()
            )),
            // The drawing imported within the limit, but the margin pushed
            // the stock past it; refused rather than written as a project
            // `check` rejects.
            JobError::StockTooLarge {
                width_mm,
                height_mm,
                margin_mm,
                limit_mm,
            } => Failure::error(format!(
                "{} with a {margin_mm} mm margin needs a {width_mm:.2} × {height_mm:.2} mm stock, \
                 larger than the {limit_mm} mm limit; make the drawing smaller",
                args.drawing.display(),
            )),
            other => Failure::error(other),
        })?;
    let text = dc_project::save(&project).map_err(Failure::error)?;
    write_new(&output, text.as_bytes())?;

    report(&project, &output, &text)?;
    Ok(ExitCode::SUCCESS)
}

/// Whether `init` reads the file as a model, and not as a drawing or a
/// picture to Photo V-Carve: a mesh and a TIFF are always a model; a PNG
/// or a JPEG is one when `--depth` says its brightness is height (or
/// `--white-at` or `--black-at`, refused since, so that the refusal names
/// the flags that replaced them).
fn is_model(args: &InitArgs) -> bool {
    let heights_asked = args.model.depth.is_some()
        || args.model.white_at.is_some()
        || args.model.black_at.is_some();
    model::format_by_name(&args.drawing)
        // An SVG given to `init` is a drawing, whatever is asked: the
        // entry point decides (contour heightmap addendum, capability 180).
        .filter(|format| *format != ModelFormat::Svg)
        .is_some_and(|format| format.is_mesh() || format == ModelFormat::Tiff || heights_asked)
}

/// `init` on a model: the project *New from model…* starts.
fn init_model(args: &InitArgs, post: dc_project::PostProcessorRef) -> Result<ExitCode, Failure> {
    if args.join_tolerance.is_some() || !args.layers.is_empty() {
        return Err(Failure::usage(
            "--join-tolerance and --layer apply to DXF drawings only",
        ));
    }
    let output = args
        .output
        .clone()
        .unwrap_or_else(|| args.drawing.with_extension("dcv"));
    if output.exists() {
        return Err(output_exists(&output));
    }
    let (bytes, source) = dreamcarve_shell::model_source::read(&output, &args.drawing)?;
    let file = model::read_model(&args.drawing, &bytes)?;
    let name = model::model_name(&args.drawing);
    let refused = |error| model::placement_failure(&args.drawing, error);
    let project = match &file {
        ModelFile::Mesh(mesh) => {
            let sized = args.width.is_some() || args.height.is_some();
            let choice = model::mesh_choice(name, args.units, sized, &args.model)?;
            // `--units` when given; else millimetres, which a 3MF is read
            // in.
            let display_units = args.units.map_or(dc_project::Units::Mm, Into::into);
            project_from::mesh(mesh, &choice, Some(&source), post, display_units)
                .map_err(refused)?
        }
        ModelFile::Heights(heights) => {
            let choice = model::heightmap_choice(name, args.width, args.height, &args.model)?;
            let display_units = args
                .units
                .map(UnitsArg::of_project)
                .transpose()?
                .unwrap_or(dc_project::Units::Mm);
            project_from::heightmap(heights, &choice, Some(&source), post, display_units)
                .map_err(refused)?
        }
        // `is_model` keeps an SVG a drawing: `init` never reads one as a
        // model (contour heightmap addendum, capability 180).
        ModelFile::Contour(_) => {
            return Err(Failure::usage(
                "an SVG given to `init` is a drawing; add it as a model with `dreamcarve model add`",
            ));
        }
    };
    let text = dc_project::save(&project).map_err(Failure::error)?;
    write_new(&output, text.as_bytes())?;
    outln!(
        "Wrote {}: stock {:.2} × {:.2} × {:.2} mm, post-processor {}, {} model(s) from {}.",
        output.display(),
        project.stock.width_mm,
        project.stock.height_mm,
        project.stock.thickness_mm.unwrap_or(0.0),
        project.post_processor.id,
        project.models.len(),
        source.path,
    )?;
    model::report_added(
        &project,
        &project.models,
        project.groups.first(),
        &output,
        &source,
    )?;
    outln!(
        "Next: add a tool and the operations that cut the model, then run `dreamcarve check {}`.",
        output.display()
    )?;
    Ok(ExitCode::SUCCESS)
}

/// Prints an SVG import's `warnings` and the 49a import checks of `bytes`
/// ([`dc_job::checks::svg`]) as `warning: <code>: <message>`. The checks
/// count the text, images, clip paths and masks over the whole document,
/// so they stand in for the importer's own per-group warnings about them;
/// the rest of the importer's come first. Nothing here changes the
/// project or the exit status. The app's Import drawing sheet lists the
/// same lines.
fn print_svg_warnings(warnings: &[ImportWarning], bytes: &[u8]) -> Result<(), Failure> {
    // The checks never change the outcome: a drawing they cannot measure
    // is imported all the same, with a note.
    let checks = checks::svg(bytes).unwrap_or_else(|skipped| {
        errln!("{}", skipped.line());
        Vec::new()
    });
    for warning in warnings
        .iter()
        .filter(|w| !checks::counted_by_svg_checks(w))
    {
        errln!("warning: {}: {warning}", warning.code());
    }
    for check in &checks {
        errln!("{}", check.line());
    }
    Ok(())
}

/// Imports an SVG and prints what was read.
fn import_svg_drawing(
    args: &InitArgs,
    bytes: &[u8],
) -> Result<(Drawing, Vec<ImportWarning>), Failure> {
    let (import, warnings) = import_svg(bytes, &SvgImportOptions::new())
        .map_err(|e| Failure::error(format!("cannot import {}: {e}", args.drawing.display())))?;
    outln!(
        "Imported {} shape(s) from {}: page units {}, 1 user unit = {:.4} mm.",
        import.definitions.len(),
        args.drawing.display(),
        import.units,
        import.mm_per_user_unit
    )?;
    Ok((Drawing::Svg(import), warnings))
}

/// Imports a DXF with the DXF-only flags and prints what was read. A file
/// with no usable `$INSUNITS` is refused with the flag to pass.
fn import_dxf_drawing(
    args: &InitArgs,
    bytes: &[u8],
) -> Result<(Drawing, Vec<ImportWarning>), Failure> {
    let options = DxfImportOptions {
        units: args.units.map(UnitsArg::of_project).transpose()?,
        join_tolerance_mm: args.join_tolerance.unwrap_or(JOIN_TOLERANCE_DEFAULT_MM),
        layers: (!args.layers.is_empty()).then(|| args.layers.clone()),
        ..DxfImportOptions::new()
    };
    let (import, warnings) = import_dxf(bytes, &options).map_err(|e| {
        let hint = match e {
            ImportError::UnitsUnknown { .. } => "; pass `--units mm|inch`",
            _ => "",
        };
        Failure::error(format!(
            "cannot import {}: {e}{hint}",
            args.drawing.display()
        ))
    })?;
    let units = match (args.units, import.units) {
        (Some(units), _) => format!("units {units} (from --units)"),
        (None, Some(units)) => format!("units {units} (from $INSUNITS)"),
        // Unreachable: without either, the import fails above.
        (None, None) => "units unknown".to_owned(),
    };
    outln!(
        "Imported {} shape(s) from {}: {units}, 1 drawing unit = {:.4} mm.",
        import.definitions.len(),
        args.drawing.display(),
        import.mm_per_unit
    )?;
    Ok((Drawing::Dxf(import), warnings))
}

/// The project name: the drawing's file name without its extension.
fn project_name(drawing: &Path) -> String {
    drawing.file_stem().map_or_else(
        || "untitled".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// Prints what was written and what the user must do next: one line per
/// value to set, located in `text`, the file as written.
fn report(project: &Project, output: &Path, text: &str) -> Result<(), Failure> {
    let targets = project
        .operations
        .iter()
        .map(|op| op.targets().len())
        .sum::<usize>();
    let untargeted = project.instances.len() - targets.min(project.instances.len());
    outln!(
        "Wrote {}: stock {:.2} × {:.2} mm, post-processor {}, {} shape(s) targeted by Profile.",
        output.display(),
        project.stock.width_mm,
        project.stock.height_mm,
        project.post_processor.id,
        targets,
    )?;
    if untargeted > 0 {
        outln!(
            "{untargeted} shape(s) are open paths and are not cut; `dreamcarve check` lists them."
        )?;
    }
    values_to_set(project, output, text)?;
    outln!(
        "Next: edit {} and replace each `null` listed above. To cut through whatever the \
         stock's thickness, set `depth_mm` to `\"through\"`; the cut goes \
         `through_cut_allowance_mm` below it. Then run `dreamcarve check {}`.",
        output.display(),
        output.display()
    )
}

/// Prints the values `export` refuses without, one a line, each located
/// in `text`, the file as written.
fn values_to_set(project: &Project, output: &Path, text: &str) -> Result<(), Failure> {
    outln!("Values to set; export refuses until every one is set:")?;
    let map = SourceMap::parse(text).ok();
    for problem in validate(project).iter().filter(|p| p.is_unset_value()) {
        let at = problem
            .field()
            .and_then(|field| map.as_ref()?.locate(&field));
        match at {
            Some(at) => outln!("{}:{at}: {problem}", output.display())?,
            None => outln!("{problem}")?,
        }
    }
    Ok(())
}

/// [`report`] for a picture's project: the bitmap and the Photo V-Carve
/// written, then the values to set (the thickness, the maximum depth, the
/// V-bit's feeds and speed).
fn report_picture(project: &Project, output: &Path, text: &str) -> Result<(), Failure> {
    for bitmap in &project.bitmaps {
        outln!(
            "Wrote {}: stock {:.2} × {:.2} mm, post-processor {}, picture {} ({} × {} px) \
             on {:.3} × {:.3} mm at ({:.3}, {:.3}), carved by one Photo V-Carve.",
            output.display(),
            project.stock.width_mm,
            project.stock.height_mm,
            project.post_processor.id,
            bitmap.id,
            bitmap.width_px,
            bitmap.height_px,
            bitmap.width_mm,
            bitmap.height_mm,
            bitmap.x_mm,
            bitmap.y_mm,
        )?;
    }
    values_to_set(project, output, text)?;
    outln!(
        "Next: edit {} and replace each `null` listed above; the tool is a 60° V-bit, so set \
         the one you have. Then run `dreamcarve check {}`.",
        output.display(),
        output.display()
    )
}
