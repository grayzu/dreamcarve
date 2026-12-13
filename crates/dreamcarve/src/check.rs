// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `dreamcarve check <dcv>`: runs the export pipeline ([`dc_job::build()`])
//! without writing anything and prints every error and warning it finds,
//! including each open path, which validation reports because Profile never
//! cuts it (functional spec, capabilities 4 and 8), and each model file
//! that has changed since its model was read (phase 7, S27), then, when the program
//! could be built, its extents (#62) and estimated run time (capability
//! 30) as `export` prints them, for each program when there is one per tool
//! run (#95). Exits 1 when any error was found.
//!
//! The one file it may write is `--preview`'s SVG (addendum A5), when
//! every operation generated its toolpath, whatever else was found.
//!
//! Every value the user has yet to set is an error, so one run lists all of
//! them, each as `coaster.dcv:line:column: error: …` (#76).

use std::process::ExitCode;

use dc_job::summary::{
    by_setup, describe_carves, describe_extents, largest_tool_radius_mm, setup_heading,
    tool_radius_mm,
};
use dc_job::{Built, Estimates, ProgramSplit, preview};
use dreamcarve_shell::StagedFile;

use crate::cli::{CheckArgs, Failure};
use crate::config;
use crate::export;
use crate::output::outln;

/// The date filled into the discarded program. It never reaches a file.
const CHECK_DATE: &str = "check";

/// Runs `check`.
pub fn run(args: &CheckArgs) -> Result<ExitCode, Failure> {
    if let Some(preview) = &args.preview {
        export::check_preview_path(preview, &args.dcv)?;
    }
    let (project, file) = export::load_project(&args.dcv)?;
    let estimate_settings = config::estimate_settings()?;
    // `check` has no split flags: it reports what a plain `export` would.
    let Built {
        programs,
        findings,
        generated,
    } = dc_job::build(&project, ProgramSplit::ProjectDefault, CHECK_DATE);
    // Where a plain `export` would write its programs; with none, the one
    // program's default path.
    let boards = by_setup(&project);
    let mut outputs = export::output_paths(None, &args.dcv, &project, &programs)?;
    if programs.is_empty() {
        outputs = vec![
            args.dcv
                .with_extension(&project.post_processor.file_extension),
        ];
    }
    if let Some(preview) = &args.preview {
        export::check_preview_not_program(preview, &outputs)?;
    }
    let estimates = Estimates::new(&project, &programs, estimate_settings);

    // #498: what migrating the file changed that the user should know.
    for note in &file.notes {
        outln!("{}: note: {note}", args.dcv.display())?;
    }
    for error in &findings.errors {
        outln!("{}", file.describe("error", error))?;
    }
    for warning in &findings.warnings {
        outln!("{}", file.describe("warning", warning))?;
    }
    // Sub-phase 3.4 (49a): the import checks that still apply to a
    // project, read from its shapes. The app's Warnings drawer lists the
    // same ones (`dc_job::checks`).
    let design = dc_job::checks::project(&project);
    for check in &design {
        outln!("{}", check.line())?;
    }
    // Phase 7, S27: a model file that has changed and has not been
    // taken. The program is the project's model; the user is told.
    let sources = crate::model::source_warnings(&project, &args.dcv);
    for line in &sources {
        outln!("{line}")?;
    }
    // #677: a tapered ball nose's values, as `tools list` prints them, so
    // its taper per side and its cutting diameter are read back.
    for tool in &project.tools {
        if let Some(line) = crate::tools::tool_line(tool.id.as_str(), tool) {
            outln!("{line}")?;
        }
    }
    // Phase 3: a carve's depth follows its shapes, so its deepest cut is
    // stated.
    for line in describe_carves(&project, generated.as_deref().unwrap_or_default()) {
        outln!("{line}")?;
    }
    // #681: an Inlay cut with a tapered ball nose: how far its seat moves
    // for an error in the bit's numbers, so the user test-fits first.
    for line in dc_job::summary::seat_lines(&project) {
        outln!("{line}")?;
    }
    // #62: where the program would take the tool, and capability 30: how
    // long it would run, as `export` prints them; for each program when
    // there is one per tool run (#95), then the total.
    if let [program] = programs.as_slice()
        && !boards
    {
        let radius_mm = largest_tool_radius_mm(&project);
        for line in describe_extents(&project, program, radius_mm) {
            outln!("{line}")?;
        }
        outln!("{}", estimates.program_line(0))?;
    } else {
        let mut board = None;
        for (k, program) in programs.iter().enumerate() {
            // #498, S28: each setup's programs (a board's, a side's) under
            // its heading, named as `export` names them, the turn said
            // before the bottom side's.
            if boards {
                if board != Some(program.setup_key()) {
                    board = Some(program.setup_key());
                    if let Some(turn) = dc_job::summary::between_setups(&project, program) {
                        outln!("{turn}")?;
                    }
                    outln!("{}", setup_heading(&project, program))?;
                }
                // A stop after an operation, before the program after it
                // (stop-after spec, capability 241).
                if let Some(stop) = dc_job::summary::stop_instruction(program) {
                    outln!("{stop}")?;
                }
                let name = outputs
                    .get(k)
                    .and_then(|o| o.file_name())
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                outln!("Program {name} (T{}):", program.first_tool.number)?;
            } else {
                if let Some(stop) = dc_job::summary::stop_instruction(program) {
                    outln!("{stop}")?;
                }
                outln!("Program {} (T{}):", k + 1, program.first_tool.number)?;
            }
            let radius_mm = tool_radius_mm(&project, program);
            for line in describe_extents(&project, program, radius_mm) {
                outln!("  {line}")?;
            }
            outln!("  {}", estimates.program_line(k))?;
        }
        if let Some(total) = estimates.total_line() {
            outln!("{total}")?;
        }
    }
    // Addendum A5: the preview is written when every operation generated,
    // whatever the warnings, and even if the programs then failed.
    if let Some(preview_path) = &args.preview {
        match &generated {
            Some(generated) => {
                let svg = preview::render_generated(&project, generated);
                StagedFile::write(preview_path, svg.as_bytes())?.commit()?;
                outln!("Wrote preview {}.", preview_path.display())?;
            }
            None => outln!("Preview not written: not every operation generated a toolpath.")?,
        }
    }
    outln!(
        "{}: {} error(s), {} warning(s)",
        args.dcv.display(),
        findings.errors.len(),
        findings.warnings.len() + design.len() + sources.len()
    )?;
    Ok(if findings.errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
