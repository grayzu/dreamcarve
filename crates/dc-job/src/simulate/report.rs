// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The facts of a simulation as `simulate` prints them (phase 6
//! functional spec, capabilities 122 and 125): the board and its cells,
//! what was cut and how long the moves take, the deepest cut and its
//! operation, where the stock is cut through, the volume removed, and the
//! tools shown as plain cylinders; then the uncut material, and, for a
//! project with a model, the gouges (phase 7, capability 152).
//!
//! A two-sided stock is reported a side at a time (two-sided functional
//! spec, capabilities 166 and 168; `docs/specs/phase-7/two-sided-design.md`,
//! "The report and the picture"): one line for the stock
//! ([`describe_stock`]), then under each side's heading
//! ([`face_heading`]) the lines a one-sided stock has, of that face
//! alone ([`describe_face`], and its uncut material and gouges, measured
//! from the face that is up), with the turn's instruction
//! ([`crate::summary::turn_instruction`]) between the sides, and last
//! what only both faces can say ([`describe_solid`]). A depth, a "cut
//! through" and a volume under a side's heading are that face's own: a
//! face is cut through where its own cut reaches the bed it lies on,
//! and the two sides' volumes together count twice what both removed,
//! which the last part's volume does not.

use dc_geometry::{Point, Rect};
use dc_project::{Face, Project, Units};
use dc_sim::{Comparison, Facts, Grid, Heightfield, SolidFacts, Timeline};

use super::{BoardPlan, PlannedRun};
use crate::summary::describe_length;

const MM_PER_INCH: f64 = 25.4;

/// The report of `field`, the stock the first `runs_cut` runs of `board`
/// leave, with their `facts`.
#[must_use]
pub fn describe(
    project: &Project,
    board: &BoardPlan,
    field: &Heightfield,
    runs_cut: usize,
    facts: &Facts,
) -> Vec<String> {
    let mut lines = vec![describe_stock(project, board, field.grid())];
    lines.extend(describe_face(project, board, runs_cut, facts));
    lines
}

/// The report's first line: the board, its size and its cells on
/// `grid`. A board cut from both sides ([`BoardPlan::turn`]) says so,
/// and that each face has those cells.
#[must_use]
pub fn describe_stock(project: &Project, board: &BoardPlan, grid: &Grid) -> String {
    let name = match board.board {
        dc_project::Board::Female => "the stock",
        dc_project::Board::Male => "the male board",
    };
    let (sides, a_face) = if board.turn.is_some() {
        (", cut from both sides", " a face")
    } else {
        ("", "")
    };
    format!(
        "Simulated {name}, {} × {} × {}{sides}, as {} × {} cells of {}{a_face}.",
        describe_length(project, board.width_mm),
        describe_length(project, board.height_mm),
        describe_length(project, board.thickness_mm),
        grid.nx(),
        grid.ny(),
        describe_length(project, grid.cell_mm()),
    )
}

/// The heading of a side's part of a two-sided stock's report: `Top
/// side, the stock as set up:` or `Bottom side, the stock turned over
/// left to right:`, in the words of the programs' headings
/// ([`crate::summary::setup_heading`]).
#[must_use]
pub fn face_heading(project: &Project, face: Face) -> String {
    match (face, project.stock.sides.flip()) {
        (Face::Top, _) => "Top side, the stock as set up:".to_owned(),
        (Face::Bottom, Some(flip)) => {
            format!("Bottom side, the stock turned over {}:", flip.describe())
        }
        (Face::Bottom, None) => "Bottom side, the stock turned over:".to_owned(),
    }
}

/// What the first `runs_cut` runs of `board` cut, with their `facts`:
/// [`describe`] less its first line. For one face of a two-sided stock,
/// `board` is that face's plan ([`BoardPlan::on_face`]) and `facts`
/// those of its field, so every depth is from the face that is up and
/// "cut through" is to the bed that face lies on.
#[must_use]
pub fn describe_face(
    project: &Project,
    board: &BoardPlan,
    runs_cut: usize,
    facts: &Facts,
) -> Vec<String> {
    let runs = board.runs.get(..runs_cut).unwrap_or(&board.runs);
    let mut lines = Vec::new();
    let mut ops: Vec<usize> = runs.iter().map(|r| r.op_index).collect();
    ops.dedup();
    ops.sort_unstable();
    ops.dedup();
    let sims: Vec<_> = runs.iter().map(|r| r.sim.clone()).collect();
    lines.push(format!(
        "{} in {}, {} of moves.",
        count(ops.len(), "operation"),
        count(runs.len(), "tool run"),
        describe_duration(Timeline::of(&sims).total_s()),
    ));
    if runs.len() < board.runs.len() {
        lines.push(format!(
            "The {} after them are left out (--until).",
            count(board.runs.len() - runs.len(), "tool run")
        ));
    }

    match facts.deepest_run.and_then(|k| runs.get(usize::from(k))) {
        Some(run) => lines.push(format!(
            "Deepest cut: {} by {}.",
            describe_length(project, facts.deepest_mm),
            operation(project, run)
        )),
        None => lines.push("Nothing is cut.".to_owned()),
    }
    if facts.through_runs.is_empty() {
        lines.push("Not cut through anywhere.".to_owned());
    } else {
        let mut by: Vec<String> = Vec::new();
        for run in facts
            .through_runs
            .iter()
            .filter_map(|&k| runs.get(usize::from(k)))
        {
            let name = operation(project, run);
            if !by.contains(&name) {
                by.push(name);
            }
        }
        lines.push(format!(
            "Cut through: {} by {}.",
            describe_area(project, facts.through_mm2),
            by.join(", ")
        ));
    }
    if facts.deepest_run.is_some() {
        lines.push(format!("Removed: {}.", volume(project, facts.removed_mm3)));
    }

    let mut plain: Vec<String> = Vec::new();
    for run in facts.plain_runs.iter().filter_map(|&k| runs.get(k)) {
        let name = project
            .tools
            .iter()
            .find(|t| t.id == run.tool)
            .map_or_else(|| run.tool.to_string(), |t| format!("`{}`", t.name));
        if !plain.contains(&name) {
            plain.push(name);
        }
    }
    if !plain.is_empty() {
        lines.push(format!(
            "Shown as {}: {}. The project holds no point angle for a drill and no shape for an engraving bit.",
            if plain.len() == 1 {
                "a plain cylinder"
            } else {
                "plain cylinders"
            },
            plain.join(", ")
        ));
    }
    lines
}

/// What only both faces of a two-sided stock can say (`facts`, from
/// [`dc_sim::Solid::facts`]): where the stock is open, because the two
/// sides' cuts meet or one side cuts through alone, the thinnest that
/// is left between the faces where it is not, and the volume removed
/// from both sides, counted once.
#[must_use]
pub fn describe_solid(project: &Project, facts: &SolidFacts) -> Vec<String> {
    let mut lines = vec!["Both sides together:".to_owned()];
    if facts.open_mm2 > 0.0 {
        lines.push(format!(
            "Open through the stock: {}.",
            describe_area(project, facts.open_mm2)
        ));
    } else {
        lines.push("Open nowhere: the two sides do not meet, and neither cuts through.".to_owned());
    }
    if facts.thinnest_mm > 0.0 {
        lines.push(format!(
            "Thinnest left between the two sides: {}.",
            describe_length(project, facts.thinnest_mm)
        ));
    } else {
        lines.push("Nothing is left between the two sides.".to_owned());
    }
    lines.push(format!(
        "Removed from both sides, counted once: {}.",
        volume(project, facts.removed_mm3)
    ));
    lines
}

/// The uncut material of a simulation as `simulate` lists it (capability
/// 120): for each operation whose shape asks for more than was cut, how
/// many places, their area and the most that is left, or one line saying
/// there is none. `uncut_mm` is the threshold the comparison was made
/// with and `cell_mm` the grid's cell.
#[must_use]
pub fn describe_uncut(
    project: &Project,
    comparison: &Comparison,
    uncut_mm: f64,
    cell_mm: f64,
) -> Vec<String> {
    let over = describe_length(project, uncut_mm);
    if comparison.places.is_empty() {
        return vec![format!(
            "No uncut material: nowhere is the stock more than {over} above what the shapes ask for."
        )];
    }
    let mut lines = vec![format!(
        "Uncut material, more than {over} above what the shapes ask for:"
    )];
    let mut k = 0;
    while let Some(first) = comparison.places.get(k) {
        let of_op = comparison
            .places
            .iter()
            .skip(k)
            .take_while(|p| p.op == first.op);
        let (mut places, mut mm2, mut height_mm) = (0, 0.0, 0.0_f64);
        for place in of_op {
            places += 1;
            mm2 += place.area_mm2;
            height_mm = height_mm.max(place.height_mm);
        }
        let name = first
            .op
            .and_then(|index| project.operations.get(usize::from(index)))
            .map_or_else(
                || "an operation".to_owned(),
                |op| {
                    if op.name().is_empty() {
                        format!("{}", op.id())
                    } else {
                        format!("`{}` ({})", op.name(), op.id())
                    }
                },
            );
        lines.push(format!(
            "  {name}: {}, {}, up to {}",
            count(places, "place"),
            describe_area(project, mm2),
            describe_length(project, height_mm)
        ));
        k += places;
    }
    lines.push(format!(
        "A place narrower than about two cells ({}) is not found.",
        describe_length(project, 2.0 * cell_mm)
    ));
    lines
}

/// The gouges of a simulation as `simulate` lists them (phase 7
/// functional spec, capability 152): for each operation that cut into
/// material that must stay, how many places, their area and the deepest
/// it went, or one line saying there is none. `board` is the plan the
/// stock was cut by, whose runs the comparison names its gouges by, and
/// `gouge_mm` the threshold the comparison was made with.
#[must_use]
pub fn describe_gouges(
    project: &Project,
    board: &BoardPlan,
    comparison: &Comparison,
    gouge_mm: f64,
) -> Vec<String> {
    let under = describe_length(project, gouge_mm);
    if comparison.gouges.is_empty() {
        return vec![format!(
            "No gouges: nowhere is the stock more than {under} below what must stay."
        )];
    }
    let mut lines = vec![format!("Gouges, more than {under} below what must stay:")];
    for group in gouges_by_operation(board, comparison) {
        let name = group
            .op_index
            .and_then(|index| project.operations.get(index))
            .map_or_else(
                || "an operation".to_owned(),
                |op| {
                    if op.name().is_empty() {
                        format!("{}", op.id())
                    } else {
                        format!("`{}` ({})", op.name(), op.id())
                    }
                },
            );
        lines.push(format!(
            "  {name}: {}, {}, up to {}",
            count(group.places, "place"),
            describe_area(project, group.area_mm2),
            describe_length(project, group.depth_mm)
        ));
    }
    lines
}

/// The gouges one operation cut.
#[derive(Debug, Clone, PartialEq)]
pub struct GougeGroup {
    /// The operation's place in the project's list when the plan was
    /// made; `None` for gouges no run of the plan cut.
    pub op_index: Option<usize>,
    /// How many places.
    pub places: usize,
    /// Their area together, mm².
    pub area_mm2: f64,
    /// The deepest any is below what must stay, mm.
    pub depth_mm: f64,
    /// The box round them, mm, on the board.
    pub bounds: Rect,
}

/// The gouges of `comparison` by the operation that cut them, in the
/// project's order of operations: a gouge names a tool run of `board`,
/// and an operation's runs are one group.
#[must_use]
pub fn gouges_by_operation(board: &BoardPlan, comparison: &Comparison) -> Vec<GougeGroup> {
    let mut groups: Vec<GougeGroup> = Vec::new();
    for place in &comparison.gouges {
        let op_index = place
            .op
            .and_then(|run| board.runs.get(usize::from(run)))
            .map(|run| run.op_index);
        match groups.iter_mut().find(|g| g.op_index == op_index) {
            Some(group) => {
                group.places += 1;
                group.area_mm2 += place.area_mm2;
                group.depth_mm = group.depth_mm.max(place.height_mm);
                group.bounds = Rect {
                    min: Point::new(
                        group.bounds.min.x.min(place.bounds.min.x),
                        group.bounds.min.y.min(place.bounds.min.y),
                    ),
                    max: Point::new(
                        group.bounds.max.x.max(place.bounds.max.x),
                        group.bounds.max.y.max(place.bounds.max.y),
                    ),
                };
            }
            None => groups.push(GougeGroup {
                op_index,
                places: 1,
                area_mm2: place.area_mm2,
                depth_mm: place.height_mm,
                bounds: place.bounds,
            }),
        }
    }
    // By operation; gouges no run cut come last.
    groups.sort_by_key(|g| g.op_index.unwrap_or(usize::MAX));
    groups
}

/// A run's operation as a message names it: its name and its id.
fn operation(project: &Project, run: &PlannedRun) -> String {
    match project.operations.get(run.op_index) {
        Some(op) if !op.name().is_empty() => format!("`{}` ({})", op.name(), run.op),
        _ => format!("{}", run.op),
    }
}

/// `1 tool run`, `3 tool runs`.
fn count(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// An area in the project's units: `8.7 mm²`, `0.013 in²`. The report's
/// and the Simulate step's uncut material rows'.
#[must_use]
pub fn describe_area(project: &Project, mm2: f64) -> String {
    match project.display_units {
        Units::Mm => format!("{mm2:.1} mm²"),
        Units::Inch => format!("{:.3} in²", mm2 / (MM_PER_INCH * MM_PER_INCH)),
    }
}

/// A volume in the project's units: `45.31 cm³`, `2.765 in³`.
fn volume(project: &Project, mm3: f64) -> String {
    match project.display_units {
        Units::Mm => format!("{:.2} cm³", mm3 / 1000.0),
        Units::Inch => format!("{:.3} in³", mm3 / (MM_PER_INCH * MM_PER_INCH * MM_PER_INCH)),
    }
}

/// A time as the estimate writes one: `14 min 5 s`. The report's and
/// the Simulate step's rows'.
#[must_use]
pub fn describe_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round();
    let hours = (total / 3600.0).floor();
    let minutes = ((total - hours * 3600.0) / 60.0).floor();
    let secs = total - hours * 3600.0 - minutes * 60.0;
    if hours > 0.0 {
        format!("{hours:.0} h {minutes:.0} min {secs:.0} s")
    } else if minutes > 0.0 {
        format!("{minutes:.0} min {secs:.0} s")
    } else {
        format!("{secs:.0} s")
    }
}
