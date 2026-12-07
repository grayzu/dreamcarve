// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! `dreamcarve simulate <dcv>` (phase 6 functional spec, capability 125):
//! cuts the project's runs into its stock as the app's Simulate step
//! does, prints what the stock is like then, with its uncut material
//! and, for a project with a model, its gouges (phase 7, capability
//! 153), and with `--out` writes it as a 16-bit grayscale PNG.
//!
//! It reads the runs `export` writes ([`dc_job::build()`], then
//! [`dc_job::simulate::plan`]) and changes nothing (S22). A project
//! `check` refuses is refused with `check`'s lines. The one file it may
//! write is the picture, and only over nothing or over a picture it
//! wrote before.
//!
//! The stock of a two-sided project is cut from both faces (two-sided
//! functional spec, capabilities 166 and 168): the report has the top
//! side, the turn, the bottom side and then what is left between them,
//! and `--out part.png` writes `part-top.png` and `part-bottom.png`,
//! each face as the machine sees it. `--side` reports and writes one.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dc_job::sim::{
    CellSpec, GOUGE_MM, GOUGE_RANGE_MM, Grid, Heightfield, Outcome, Quality, SimRun, Solid,
    UNCUT_MM, UNCUT_RANGE_MM, build, compare, facts,
};
use dc_job::simulate::{
    BoardPlan, describe, describe_face, describe_gouges, describe_solid, describe_stock,
    describe_uncut, design, design_on, face_heading, face_heightmap_png, heightmap_png,
    is_heightmap, plan,
};
use dc_job::{Built, EmitOp, ProgramSplit};
use dc_project::{Board, Face, Project, Turn};
use dreamcarve_shell::StagedFile;

use crate::cli::{Failure, QualityArg, SimulateArgs};
use crate::config;
use crate::export;
use crate::output::outln;

/// The date filled into the discarded programs. It never reaches a file.
const SIMULATE_DATE: &str = "simulate";

/// Runs `simulate`.
pub fn run(args: &SimulateArgs) -> Result<ExitCode, Failure> {
    if let Some(out) = &args.out {
        check_out_path(out, &args.dcv)?;
    }
    let (project, file) = export::load_project(&args.dcv)?;
    let estimate_settings = config::estimate_settings()?;
    let Built {
        findings,
        generated,
        ..
    } = dc_job::build(&project, ProgramSplit::ProjectDefault, SIMULATE_DATE);
    // What `check` refuses, with its lines.
    for error in &findings.errors {
        outln!("{}", file.describe("error", error))?;
    }
    let Some(generated) = generated.filter(|_| findings.errors.is_empty()) else {
        return Err(Failure::error(format!(
            "{} has {} error(s); nothing was simulated",
            args.dcv.display(),
            findings.errors.len()
        )));
    };

    let plan = plan(&project, &generated, &estimate_settings).map_err(Failure::error)?;
    let wanted = args.board.map_or(Board::Female, Board::from);
    let Some(board) = plan.board(wanted) else {
        return Err(Failure::error(format!(
            "{} cuts no {} board",
            args.dcv.display(),
            wanted.as_str()
        )));
    };
    if let Some(side) = args.side
        && board.turn.is_none()
    {
        // As `export --side` says it of a project with one side.
        return Err(Failure::error(if project.stock.sides.is_two() {
            format!(
                "--side {}: the {} board is not turned over, so it has no side to choose: leave --side out",
                Face::from(side).as_str(),
                wanted.as_str()
            )
        } else {
            "the project is cut from one side, so there is no side to choose: leave --side out"
                .to_owned()
        }));
    }
    let runs_cut = match &args.until {
        None => board.runs.len(),
        Some(op) => board
            .runs
            .iter()
            .rposition(|run| run.op.as_str() == op)
            .map(|last| last + 1)
            .ok_or_else(|| {
                Failure::error(format!(
                    "--until {op}: no enabled operation of that id cuts the {} board",
                    wanted.as_str()
                ))
            })?,
    };

    let uncut_mm = match args.uncut_over {
        None => UNCUT_MM,
        Some(mm) if (UNCUT_RANGE_MM.0..=UNCUT_RANGE_MM.1).contains(&mm) => mm,
        Some(mm) => {
            return Err(Failure::error(format!(
                "--uncut-over must be from {} to {} mm, not {mm}",
                UNCUT_RANGE_MM.0, UNCUT_RANGE_MM.1
            )));
        }
    };
    let gouge_mm = match args.gouge_over {
        None => GOUGE_MM,
        Some(mm) if (GOUGE_RANGE_MM.0..=GOUGE_RANGE_MM.1).contains(&mm) => mm,
        Some(mm) => {
            return Err(Failure::error(format!(
                "--gouge-over must be from {} to {} mm, not {mm}",
                GOUGE_RANGE_MM.0, GOUGE_RANGE_MM.1
            )));
        }
    };
    let spec = match (args.cell, args.quality) {
        (Some(cell_mm), _) => CellSpec::CellMm(cell_mm),
        (None, quality) => CellSpec::Quality(quality.map_or(Quality::Standard, Quality::from)),
    };
    let grid = Grid::of(board.width_mm, board.height_mm, spec).map_err(Failure::error)?;
    if board.turn.is_some() {
        let job = TwoSided {
            project: &project,
            board,
            generated: &generated,
            grid,
            runs_cut,
            uncut_mm,
            gouge_mm,
        };
        return job.run(args);
    }
    let sim_runs = board.sim_runs();
    let cut = sim_runs.get(..runs_cut).unwrap_or(&sim_runs);
    let field = cut_field(grid, board.thickness_mm, cut)?;

    let found = facts(&field, cut);
    for line in describe(&project, board, &field, runs_cut, &found) {
        outln!("{line}")?;
    }
    // Capability 120: what the shapes ask for and the bits did not cut.
    // Only the finished stock is compared, and only the stock is asked
    // anything: part-way, every later operation's shape would be uncut.
    if runs_cut == board.runs.len() && board.board == Board::Female {
        let asked = design(&project, board, &generated, grid);
        let found = compare(&field, &asked, uncut_mm, gouge_mm);
        for line in describe_uncut(&project, &found, uncut_mm, grid.cell_mm()) {
            outln!("{line}")?;
        }
        // Phase 7, capability 152: what was cut that must stay. Said
        // only of a project that keeps something, a model, so a project
        // with none reads as it did before there were models.
        if !asked.kept().is_empty() {
            for line in describe_gouges(&project, board, &found, gouge_mm) {
                outln!("{line}")?;
            }
        }
    }
    if let Some(out) = &args.out {
        let png = heightmap_png(&field).map_err(Failure::error)?;
        StagedFile::write(out, &png)?.commit()?;
        outln!(
            "Wrote heightmap {} ({} × {} px, 16-bit: white is the board's top, black its bottom).",
            out.display(),
            grid.nx(),
            grid.ny()
        )?;
    }
    Ok(ExitCode::SUCCESS)
}

/// The stock `runs` leave of a board `thickness_mm` thick on `grid`.
fn cut_field(grid: Grid, thickness_mm: f64, runs: &[SimRun]) -> Result<Heightfield, Failure> {
    let stock = Heightfield::uncut(grid, thickness_mm).map_err(Failure::error)?;
    match build(stock, runs, 0, &mut |_, _| {}, &mut |_| true).map_err(Failure::error)? {
        Outcome::Finished(field) => Ok(field),
        Outcome::Stopped => Err(Failure::error("the simulation was stopped")),
    }
}

/// The simulation of a stock cut from both sides.
struct TwoSided<'a> {
    project: &'a Project,
    /// The stock's plan, with its turn.
    board: &'a BoardPlan,
    generated: &'a [EmitOp],
    grid: Grid,
    /// How many of the board's runs are cut (`--until`).
    runs_cut: usize,
    uncut_mm: f64,
    gouge_mm: f64,
}

impl TwoSided<'_> {
    /// Cuts each side's runs into that side's own face, reports the top,
    /// the turn, the bottom and what is left between them, and writes a
    /// picture a face; with `--side`, that side alone.
    fn run(&self, args: &SimulateArgs) -> Result<ExitCode, Failure> {
        let (project, board, grid) = (self.project, self.board, self.grid);
        let faces: Vec<Face> = match args.side {
            Some(side) => vec![side.into()],
            None => board.faces().to_vec(),
        };
        // Every picture is checked before anything is cut or said.
        let pictures: Vec<Option<PathBuf>> = faces
            .iter()
            .map(|face| args.out.as_deref().map(|out| face_path(out, *face)))
            .collect();
        for picture in pictures.iter().flatten() {
            check_not_theirs(picture)?;
        }

        outln!("{}", describe_stock(project, board, &grid))?;
        let mut fields: Vec<(Face, Heightfield)> = Vec::with_capacity(faces.len());
        for &face in &faces {
            let on_face = board.on_face(face);
            let cut_here = board.cut_on(face, self.runs_cut);
            let sim_runs = on_face.sim_runs();
            let cut = sim_runs.get(..cut_here).unwrap_or(&sim_runs);
            let field = cut_field(grid, board.thickness_mm, cut)?;

            if face == Face::Bottom
                && faces.len() > 1
                && let Some(turn) = dc_job::summary::turn_instruction(project)
            {
                outln!("{turn}")?;
            }
            outln!("{}", face_heading(project, face))?;
            for line in describe_face(project, &on_face, cut_here, &facts(&field, cut)) {
                outln!("{line}")?;
            }
            // Each face against the design as that side sees it, once
            // the whole job is cut (capability 166).
            if self.runs_cut == board.runs.len() {
                let asked = design_on(project, board, self.generated, grid, face);
                let found = compare(&field, &asked, self.uncut_mm, self.gouge_mm);
                for line in describe_uncut(project, &found, self.uncut_mm, grid.cell_mm()) {
                    outln!("{line}")?;
                }
                if !asked.kept().is_empty() {
                    for line in describe_gouges(project, &on_face, &found, self.gouge_mm) {
                        outln!("{line}")?;
                    }
                }
            }
            fields.push((face, field));
        }
        if let [(Face::Top, top), (Face::Bottom, bottom)] = fields.as_slice() {
            let turn = Turn::of(project).map_err(Failure::error)?;
            let solid = Solid::new(top, bottom, &turn).map_err(Failure::error)?;
            for line in describe_solid(project, &solid.facts()) {
                outln!("{line}")?;
            }
        }
        for ((face, field), picture) in fields.iter().zip(&pictures) {
            let Some(picture) = picture else {
                continue;
            };
            let png = face_heightmap_png(field, *face).map_err(Failure::error)?;
            StagedFile::write(picture, &png)?.commit()?;
            outln!(
                "Wrote heightmap {} ({} × {} px, 16-bit, the {} side as the machine sees it: white is the face that is up, black the bed).",
                picture.display(),
                grid.nx(),
                grid.ny(),
                face.as_str()
            )?;
        }
        Ok(ExitCode::SUCCESS)
    }
}

/// The picture of one face of a two-sided stock for `--out out`:
/// `part.png` gives `part-top.png` and `part-bottom.png`, beside it.
fn face_path(out: &Path, face: Face) -> PathBuf {
    let stem = out.file_stem().unwrap_or_default().to_string_lossy();
    let extension = out
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    out.with_file_name(format!("{stem}-{}{extension}", face.as_str()))
}

impl From<QualityArg> for Quality {
    fn from(quality: QualityArg) -> Self {
        match quality {
            QualityArg::Draft => Self::Draft,
            QualityArg::Standard => Self::Standard,
            QualityArg::Fine => Self::Fine,
        }
    }
}

/// Refuses an `--out` path that is not a `.png`, is the project file, or
/// holds anything but a heightmap this command wrote: a picture of the
/// user's is never written over.
fn check_out_path(out: &Path, dcv: &Path) -> Result<(), Failure> {
    let png = out
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if !png {
        return Err(Failure::error(format!(
            "--out must name a .png file, not {}",
            out.display()
        )));
    }
    if export::same_path(out, dcv) {
        return Err(Failure::error(format!(
            "--out {} is the project file; refusing to write over it",
            out.display()
        )));
    }
    check_not_theirs(out)
}

/// Refuses a picture path that holds anything but a heightmap this
/// command wrote. A two-sided project's pictures are named after the
/// path `--out` gives, and each is checked as that path is.
fn check_not_theirs(out: &Path) -> Result<(), Failure> {
    if std::fs::symlink_metadata(out).is_ok() {
        let ours = dreamcarve_shell::read_capped(out, dreamcarve_shell::MAX_FILE_BYTES)
            .is_ok_and(|bytes| is_heightmap(&bytes));
        if !ours {
            return Err(Failure::error(format!(
                "--out {} exists and is not a DreamCarve heightmap (your picture?); refusing to write over it",
                out.display()
            )));
        }
    }
    Ok(())
}
