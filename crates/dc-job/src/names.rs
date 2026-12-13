// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Program file names, as the CLI writes them (`docs/specs/phase-4/design.md`,
//! "Data model → dc-job"; `export`, #95, #498). A project whose operations
//! use one tool is one program, `<stem>.<ext>`. Programs of tool runs go
//! beside it, named `<stem>-<k>-T<n>.<ext>`: `<k>` the run's place, `<n>`
//! its tool's number. With an enabled Inlay ([`by_board`]) every program
//! is named after its board, `<stem>-female-<k>-T<n>.<ext>` and
//! `<stem>-male-<k>-T<n>.<ext>`, `<k>` counting from 1 within each board,
//! however many there are.
//!
//! A two-sided project's programs are named after their side
//! (`docs/specs/phase-7/two-sided-design.md`, "Programs per side"; S28),
//! `<stem>-top-<k>-T<n>.<ext>` and `<stem>-bottom-<k>-T<n>.<ext>`, `<k>`
//! from 1 within the side, however many there are, one included: the name
//! says which way up the stock lies for the file. With an Inlay too they
//! are `-top-female-`, `-bottom-female-` and `-male-`; a male board has
//! no side.
//!
//! The stock's programs after the glue-up of an Inlay on the model's
//! surface (carved-inlay addendum, capability 211; S34) are a setup of
//! their own, `<stem>-glued-<k>-T<n>.<ext>` (`-top-glued-` in a
//! two-sided project), `<k>` from 1.
//!
//! A stop after an operation (stop-after spec, capability 241) adds a
//! program and nothing else to the names: `<k>` counts on through it.

use dc_gcode::Program;
use dc_project::Project;

use crate::summary::{by_board, by_setup};

/// What each program's name adds to the stem, in program order: nothing
/// for a project's one program, `-<k>-T<n>` for a tool run's,
/// `-<board>-<k>-T<n>` with an Inlay (#498), and `-<side>-<k>-T<n>` or
/// `-<side>-female-<k>-T<n>` in a two-sided project (S28). The caller
/// adds the extension, so a shell that writes under another extension
/// (`-o`) names its files the same way.
#[must_use]
pub fn program_suffixes(project: &Project, programs: &[Program]) -> Vec<String> {
    let boards = by_board(project);
    if programs.len() < 2 && !by_setup(project) {
        return programs.iter().map(|_| String::new()).collect();
    }
    programs
        .iter()
        .enumerate()
        .map(|(k, program)| {
            // The setup's name: its side, its board, or both.
            // The stock after a glue-up is named for it (S34).
            let board = if program.glued {
                "glued"
            } else {
                program.board.as_str()
            };
            let setup = match (program.face, boards) {
                (Some(face), true) => format!("{}-{board}-", face.as_str()),
                (Some(face), false) => format!("{}-", face.as_str()),
                (None, true) => format!("{board}-"),
                (None, false) => String::new(),
            };
            let k = if setup.is_empty() {
                k
            } else {
                programs
                    .iter()
                    .take(k)
                    .filter(|p| {
                        (p.board, p.face, p.glued) == (program.board, program.face, program.glued)
                    })
                    .count()
            };
            format!("-{setup}{}-T{}", k + 1, program.first_tool.number)
        })
        .collect()
}

/// The file name of each program under `stem`, with its post-processor's
/// extension: `coaster.nc`; `coaster-1-T1.nc`, `coaster-2-T2.nc`;
/// `dc-female-1-T2.nc`, `dc-male-1-T2.nc`; `plaque-top-1-T1.nc`,
/// `plaque-bottom-1-T1.nc`.
#[must_use]
pub fn program_names(project: &Project, stem: &str, programs: &[Program]) -> Vec<String> {
    program_suffixes(project, programs)
        .into_iter()
        .zip(programs)
        .map(|(suffix, program)| format!("{stem}{suffix}.{}", program.extension))
        .collect()
}
