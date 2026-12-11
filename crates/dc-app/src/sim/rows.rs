// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Simulate step's panel as text (phase 6 functional spec,
//! capabilities 107, 108, 114, 120 and 122): the summary line, a row an
//! operation in cut order with its runs and how far the playback is
//! through it, and the Result section's lines, with the gouges of a
//! project that has a model (phase 7, capability 152). The window draws
//! these; the tests read them without one.
//!
//! **Two sides** (two-sided functional spec, capability 166): the rows
//! are the top side's operations, the turn with the instruction the
//! programs carry, then the bottom side's, on one clock; and the Result
//! is a side at a time ([`facts_lines_on`], [`gouge_rows_on`],
//! [`uncut_rows_on`]), each face checked against the model as that face
//! sees it, then what only both say ([`solid_lines`]). A place found on
//! the bottom face is in the bottom side's frame: its box is brought to
//! project space through the turn for the click that frames it. The
//! functions without a face are the top's, which is all a one-sided
//! project has.

use std::ops::Range;

use dc_job::RunLabel;
use dc_job::sim::{Comparison, Facts, Heightfield, Timeline};
use dc_job::simulate::{
    BoardPlan, PlannedRun, bounds_turned, describe, describe_area, describe_duration,
    describe_face, describe_gouges, describe_solid, describe_uncut, gouges_by_operation,
};
use dc_project::{Face, OperationId, OriginZ, Project, Stock, ToolId, Turn};

use super::camera::Box3;
use super::job::{Built, SimState};
use super::probe::Hit;
use super::session::Blocked;
use crate::app::App;
use crate::operations::{Kind, colour_at};
use crate::strings::{StrKey, Strings};
use crate::view::coordinate;

/// Times closer than this, seconds, are the same moment: a run's end and
/// the next one's start.
const SAME_S: f64 = 1e-9;

/// How far the playback is through a row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reached {
    /// The playback has not reached it: the row is dimmed.
    Ahead,
    /// It is being cut: the part done, from 0 to 1.
    Cutting(f64),
    /// It is cut.
    Done,
}

impl Reached {
    /// Where a time is in a span of the timeline.
    fn of(time_s: f64, span_s: (f64, f64)) -> Self {
        let (start, end) = span_s;
        if time_s <= SAME_S || time_s < start - SAME_S {
            Self::Ahead
        } else if time_s >= end - SAME_S {
            Self::Done
        } else if time_s <= start + SAME_S {
            Self::Ahead
        } else {
            Self::Cutting(((time_s - start) / (end - start)).clamp(0.0, 1.0))
        }
    }
}

/// One tool run of an operation that has several.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRow {
    /// Its place in the board's plan: what a click on it plays to the
    /// end of.
    pub run: usize,
    /// What it is and what it cuts with: *Clearing · 1/4 in End Mill*.
    pub label: String,
    /// How long it takes.
    pub time: String,
    /// How far the playback is through it.
    pub reached: Reached,
}

/// One operation.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The operation.
    pub op: OperationId,
    /// Its kind, for the glyph; `None` when the project no longer has
    /// the operation (the simulation shown is an earlier project's).
    pub kind: Option<Kind>,
    /// The palette index of its colour, the Operations list's.
    pub colour: usize,
    /// Its name.
    pub name: String,
    /// Its tool's name.
    pub tool: String,
    /// How long its runs take.
    pub time: String,
    /// Its runs in the board's plan. A click on the row plays to the end
    /// of the last.
    pub runs: Range<usize>,
    /// Its runs, when it has more than one.
    pub parts: Vec<RunRow>,
    /// How far the playback is through it.
    pub reached: Reached,
}

/// Where the stock is turned over, among the rows of a two-sided job.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnRow {
    /// How many rows are before it: the top side's.
    pub before: usize,
    /// When it is on the job's clock, seconds: the top side's length.
    pub at_s: f64,
    /// The instruction the programs carry
    /// ([`dc_job::summary::turn_instruction`]).
    pub text: String,
    /// Whether the playback is past it: the bottom side has begun.
    pub passed: bool,
}

/// The rows of one board's simulation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rows {
    /// A row an operation with a run on the board, in cut order: the
    /// top side's, then the bottom side's.
    pub rows: Vec<Row>,
    /// How long the whole job takes, seconds.
    pub total_s: f64,
    /// The turn, for a stock cut from both sides.
    pub turn: Option<TurnRow>,
}

/// A tool's name, or its id when the project no longer has it.
fn tool_name(project: &Project, id: &ToolId) -> String {
    project
        .tools
        .iter()
        .find(|t| t.id == *id)
        .map_or_else(|| id.to_string(), |t| t.name.clone())
}

/// The rows of `built`, with the playback at `time_s` into the job. An
/// operation is found in `project` by its id, since the simulation shown
/// may be of the project as it was a moment ago. For a stock cut from
/// both sides the bottom side's rows follow the top's, their runs
/// numbered on through the whole job and their times after the turn.
#[must_use]
pub fn rows(project: &Project, strings: &Strings, built: &Built, time_s: f64) -> Rows {
    let top = Timeline::of(&built.runs);
    let mut rows = side_rows(project, strings, &built.plan.runs, &top, (0, 0.0), time_s);
    let Some(bottom) = &built.bottom else {
        return Rows {
            rows,
            total_s: top.total_s(),
            turn: None,
        };
    };
    let (before, at_s) = (rows.len(), top.total_s());
    let under = Timeline::of(&bottom.runs);
    rows.extend(side_rows(
        project,
        strings,
        &bottom.plan.runs,
        &under,
        (built.plan.runs.len(), at_s),
        time_s,
    ));
    Rows {
        rows,
        total_s: at_s + under.total_s(),
        turn: Some(TurnRow {
            before,
            at_s,
            text: dc_job::summary::turn_instruction(project).unwrap_or_default(),
            passed: time_s > at_s + SAME_S,
        }),
    }
}

/// The rows of one side: `plan` its runs and `timeline` their times,
/// which start `first.1` seconds into the job, its first run being run
/// `first.0` of the whole job.
fn side_rows(
    project: &Project,
    strings: &Strings,
    plan: &[PlannedRun],
    timeline: &Timeline,
    first: (usize, f64),
    time_s: f64,
) -> Vec<Row> {
    let (run0, start_s) = first;
    // A one-sided job's times are the timeline's own, to the bit.
    let on_clock = |t_s: f64| if run0 == 0 { t_s } else { start_s + t_s };
    let span = |runs: &Range<usize>| {
        let start = timeline.run_span_s(runs.start).map_or(0.0, |s| s.0);
        let end = runs
            .end
            .checked_sub(1)
            .and_then(|last| timeline.run_span_s(last))
            .map_or(start, |s| s.1);
        (on_clock(start), on_clock(end))
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut start = 0;
    while let Some(first) = plan.get(start) {
        let count = plan
            .iter()
            .skip(start)
            .take_while(|r| r.op == first.op)
            .count();
        let runs = start..start + count;
        let operation = project.operations.iter().find(|op| *op.id() == first.op);
        let kind = operation.map(|op| strings.get(Kind::of(op).label()));
        let parts = if count > 1 {
            plan.iter()
                .enumerate()
                .skip(start)
                .take(count)
                .map(|(k, run)| {
                    let tool = tool_name(project, &run.tool);
                    let label = match &run.label {
                        RunLabel::Main => strings.fmt(
                            StrKey::SimRowsMain,
                            &[("kind", kind.unwrap_or_default()), ("tool", &tool)],
                        ),
                        RunLabel::Clearing(_) => {
                            strings.fmt(StrKey::SimRowsClearing, &[("tool", &tool)])
                        }
                        RunLabel::CutOut(_) => {
                            strings.fmt(StrKey::SimRowsCutOut, &[("tool", &tool)])
                        }
                        RunLabel::Surface(_) => {
                            strings.fmt(StrKey::SimRowsPlugFace, &[("tool", &tool)])
                        }
                        RunLabel::CleanUp(_) => {
                            strings.fmt(StrKey::SimRowsCleanUp, &[("tool", &tool)])
                        }
                        RunLabel::FlushUp(_) => {
                            strings.fmt(StrKey::SimRowsFlushUp, &[("tool", &tool)])
                        }
                        RunLabel::GlueUp => strings.fmt(StrKey::SimRowsGlueUp, &[]),
                    };
                    let one = k..k + 1;
                    let (from, to) = span(&one);
                    RunRow {
                        run: run0 + k,
                        label,
                        time: describe_duration(to - from),
                        reached: Reached::of(time_s, (from, to)),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let (from, to) = span(&runs);
        rows.push(Row {
            op: first.op.clone(),
            kind: operation.map(Kind::of),
            colour: crate::operations::colour(project, &first.op)
                .unwrap_or_else(|| colour_at(first.op_index)),
            name: operation.map_or_else(|| first.op.to_string(), |op| op.name().to_owned()),
            tool: operation.map_or_else(String::new, |op| tool_name(project, op.tool())),
            time: describe_duration(to - from),
            runs: run0 + runs.start..run0 + runs.end,
            parts,
            reached: Reached::of(time_s, (from, to)),
        });
        start += count;
    }
    rows
}

/// The line under the step's title: what blocks the simulation, else
/// where it stands, else what `built` holds (*5 operations · 14 min
/// 20 s*), with its gouges when it has any (*· 2 gouges*; phase 7,
/// capability 152).
#[must_use]
pub fn summary(
    strings: &Strings,
    state: &SimState,
    blocked: Option<&Blocked>,
    built: Option<&Built>,
) -> String {
    match (blocked, state) {
        (Some(Blocked::NoOperations), _) => strings.get(StrKey::SimSummaryEmpty).to_owned(),
        (Some(Blocked::Errors(count)), _) => {
            strings.fmt(StrKey::SimSummaryBlocked, &[("count", &count.to_string())])
        }
        (Some(Blocked::Generating), _) => strings.get(StrKey::SimSummaryWaiting).to_owned(),
        (Some(Blocked::Held), _) => strings.get(StrKey::SimSummaryHeld).to_owned(),
        (None, SimState::Stopped) => strings.get(StrKey::SimSummaryStopped).to_owned(),
        (None, SimState::Failed(reason)) => {
            strings.fmt(StrKey::SimSummaryFailed, &[("reason", reason)])
        }
        (None, SimState::Building(Some(progress))) => strings.fmt(
            StrKey::SimSummaryBuilding,
            &[("percent", &percent(progress.fraction()))],
        ),
        (None, SimState::Building(None) | SimState::Empty) => {
            strings.get(StrKey::SimSummaryStarting).to_owned()
        }
        (None, SimState::Current | SimState::Stale) => match built {
            // A model and no operation (phase 7, capability 133): the
            // design was built alone, and the model is what is shown.
            Some(built) if built.run_count() == 0 && checks_gouges(built) => {
                strings.get(StrKey::SimSummaryModelOnly).to_owned()
            }
            Some(built) => {
                let mut ops: Vec<usize> = built.planned().map(|(_, r)| r.op_index).collect();
                ops.dedup();
                let held = strings.fmt(
                    StrKey::SimSummaryBuilt,
                    &[
                        ("count", &ops.len().to_string()),
                        ("time", &describe_duration(built.total_s())),
                    ],
                );
                // Gouges, where they cannot be missed (phase 7, open
                // question 5); a clean job's line says nothing of them.
                match found_gouges(strings, built) {
                    Some(gouges) => strings.fmt(
                        StrKey::SimGougesJoined,
                        &[("summary", &held), ("gouges", &gouges)],
                    ),
                    None => held,
                }
            }
            None => strings.get(StrKey::SimSummaryStarting).to_owned(),
        },
    }
}

/// *2 gouges*, for a simulation that found some; `None` for a clean
/// one and for one that checks for none.
fn found_gouges(strings: &Strings, built: &Built) -> Option<String> {
    (gouge_count(built) > 0)
        .then(|| gouge_summary(strings, built))
        .flatten()
}

/// The gouges of `built`, of both faces.
fn gouge_count(built: &Built) -> usize {
    built.comparison.gouges.len()
        + built
            .bottom
            .as_ref()
            .map_or(0, |bottom| bottom.comparison.gouges.len())
}

/// One face of a simulation, as the Result reads it.
struct Side<'a> {
    plan: &'a BoardPlan,
    finished: &'a Heightfield,
    facts: &'a Facts,
    comparison: &'a Comparison,
    /// The turn that brings the face's places to project space: the
    /// bottom's.
    turn: Option<&'a Turn>,
}

/// Face `face` of `built`; `None` for the bottom of a stock with one
/// side.
fn side(built: &Built, face: Face) -> Option<Side<'_>> {
    match face {
        Face::Top => Some(Side {
            plan: &built.plan,
            finished: &built.finished,
            facts: &built.facts,
            comparison: &built.comparison,
            turn: None,
        }),
        Face::Bottom => built.bottom.as_ref().map(|bottom| Side {
            plan: &bottom.plan,
            finished: &bottom.finished,
            facts: &bottom.facts,
            comparison: &bottom.comparison,
            turn: Some(&bottom.turn),
        }),
    }
}

/// A side's heading in the Result of a two-sided job: *Top side* or
/// *Bottom side*.
#[must_use]
pub fn side_heading(strings: &Strings, face: Face) -> &str {
    strings.get(match face {
        Face::Top => StrKey::SimSidesTop,
        Face::Bottom => StrKey::SimSidesBottom,
    })
}

/// The gouges in the step's summary line (phase 7, capability 152, open
/// question 5): *2 gouges*, exactly as [`summary`] ends with it for the
/// same arguments, for the window to draw in the error colour. `None`
/// when the line says nothing of gouges: none was found, none is
/// looked for, or the line says what stands in the simulation's way.
#[must_use]
pub fn summary_gouges(
    strings: &Strings,
    state: &SimState,
    blocked: Option<&Blocked>,
    built: Option<&Built>,
) -> Option<String> {
    let built = built.filter(|built| built.run_count() > 0)?;
    match (blocked, state) {
        (None, SimState::Current | SimState::Stale) => found_gouges(strings, built),
        _ => None,
    }
}

/// A fraction as a whole percentage.
fn percent(fraction: f64) -> String {
    format!("{:.0}", (fraction.clamp(0.0, 1.0) * 100.0).floor())
}

/// A time into the job as the transport shows it: `03:10`, and
/// `1:03:10` from an hour on.
#[must_use]
pub fn clock(seconds: f64) -> String {
    let total = if seconds.is_nan() {
        0.0
    } else {
        seconds.max(0.0).floor()
    };
    let hours = (total / 3600.0).floor();
    let minutes = ((total - hours * 3600.0) / 60.0).floor();
    let secs = total - hours * 3600.0 - minutes * 60.0;
    if hours > 0.0 {
        format!("{hours:.0}:{minutes:02.0}:{secs:02.0}")
    } else {
        format!("{minutes:02.0}:{secs:02.0}")
    }
}

/// The Result section's facts (capability 122): the CLI report's lines
/// about the finished stock, without its first two, which the panel's
/// summary and Quality already say.
#[must_use]
pub fn facts_lines(project: &Project, built: &Built) -> Vec<String> {
    describe(
        project,
        &built.plan,
        &built.finished,
        built.plan.runs.len(),
        &built.facts,
    )
    .into_iter()
    .skip(2)
    .collect()
}

/// The Result section's facts of one side of a stock cut from both
/// (two-sided capability 166): what that side's runs cut, every depth
/// from the face that is up, as the CLI report says it under the side's
/// heading. Nothing for the bottom of a stock with one side.
#[must_use]
pub fn facts_lines_on(project: &Project, built: &Built, face: Face) -> Vec<String> {
    side(built, face).map_or_else(Vec::new, |side| {
        describe_face(project, side.plan, side.plan.runs.len(), side.facts)
    })
}

/// What only both faces of a stock cut from both sides say, as the CLI
/// report's lines: *Both sides together:*, where it is open, the
/// thinnest left between the sides, the volume counted once. Nothing
/// for a stock with one side.
#[must_use]
pub fn solid_lines(project: &Project, built: &Built) -> Vec<String> {
    built
        .bottom
        .as_ref()
        .map_or_else(Vec::new, |bottom| describe_solid(project, &bottom.solid))
}

/// The Result section's uncut material (capability 120): the CLI
/// report's lines.
#[must_use]
pub fn uncut_lines(project: &Project, built: &Built) -> Vec<String> {
    describe_uncut(
        project,
        &built.comparison,
        built.settings.uncut_mm,
        built.finished.grid().cell_mm(),
    )
}

/// One operation's uncut material (capability 120).
#[derive(Debug, Clone, PartialEq)]
pub struct UncutRow {
    /// The operation whose shape asks for the cut, as its place in the
    /// project's list when the simulation was made; `None` for a place
    /// no one operation asks for.
    pub op: Option<u16>,
    /// *Square recess · 4 places · 8.7 mm² · up to 6.0 mm*.
    pub text: String,
}

/// The uncut material of `built` by operation, in the report's order:
/// its places' number, their area together and the greatest height. The
/// top face's, for a stock cut from both sides.
#[must_use]
pub fn uncut_rows(project: &Project, strings: &Strings, built: &Built) -> Vec<UncutRow> {
    uncut_rows_on(project, strings, built, Face::Top)
}

/// [`uncut_rows`] of face `face`: what that side's operations ask for
/// and its runs left standing. None for the bottom of a stock with one
/// side.
#[must_use]
pub fn uncut_rows_on(
    project: &Project,
    strings: &Strings,
    built: &Built,
    face: Face,
) -> Vec<UncutRow> {
    let Some(side) = side(built, face) else {
        return Vec::new();
    };
    let places = &side.comparison.places;
    let mut rows = Vec::new();
    let mut start = 0;
    while let Some(first) = places.get(start) {
        let of_op = places.iter().skip(start).take_while(|p| p.op == first.op);
        let (mut count, mut mm2, mut height_mm) = (0_usize, 0.0, 0.0_f64);
        for place in of_op {
            count += 1;
            mm2 += place.area_mm2;
            height_mm = height_mm.max(place.height_mm);
        }
        // The plan's operation at that place, by its id in the project
        // as it is now.
        let name = first
            .op
            .and_then(|index| {
                side.plan
                    .runs
                    .iter()
                    .find(|run| run.op_index == usize::from(index))
            })
            .and_then(|run| project.operations.iter().find(|op| *op.id() == run.op))
            .map_or_else(
                || strings.get(StrKey::SimUncutNoOperation).to_owned(),
                |op| op.name().to_owned(),
            );
        rows.push(UncutRow {
            op: first.op,
            text: strings.fmt(
                StrKey::SimUncutRow,
                &[
                    ("name", &name),
                    ("count", &count.to_string()),
                    ("area", &describe_area(project, mm2)),
                    (
                        "height",
                        &format!(
                            "{} {}",
                            crate::units::summary_text(height_mm, project.display_units),
                            crate::units::suffix(project.display_units)
                        ),
                    ),
                ],
            ),
        });
        start += count;
    }
    rows
}

/// The box round the uncut places of operation `op_index`, from the bed
/// to the stock's top: what a click on its line frames. `None` when it
/// has none.
#[must_use]
pub fn uncut_bounds(built: &Built, op_index: Option<u16>) -> Option<Box3> {
    uncut_bounds_on(built, Face::Top, op_index)
}

/// [`uncut_bounds`] of face `face`, in project space: the bottom
/// face's places are brought back through the turn.
#[must_use]
pub fn uncut_bounds_on(built: &Built, face: Face, op_index: Option<u16>) -> Option<Box3> {
    let side = side(built, face)?;
    let mut around: Option<(f64, f64, f64, f64)> = None;
    for place in side.comparison.places.iter().filter(|p| p.op == op_index) {
        let b = side
            .turn
            .map_or(place.bounds, |turn| bounds_turned(turn, place.bounds));
        around = Some(around.map_or((b.min.x, b.min.y, b.max.x, b.max.y), |a| {
            (
                a.0.min(b.min.x),
                a.1.min(b.min.y),
                a.2.max(b.max.x),
                a.3.max(b.max.y),
            )
        }));
    }
    let (x0, y0, x1, y1) = around?;
    Some(Box3 {
        min: dc_geometry::Point3::new(x0, y0, 0.0),
        max: dc_geometry::Point3::new(x1, y1, built.finished.top_z_mm()),
    })
}

/// Whether `built` checks for gouges (phase 7, capability 152): its
/// design keeps something, which is every project with a visible model.
/// The Gouges list and its *No gouges* are shown only then.
#[must_use]
pub fn checks_gouges(built: &Built) -> bool {
    !built.design.kept().is_empty()
        || built
            .bottom
            .as_ref()
            .is_some_and(|bottom| !bottom.design.kept().is_empty())
}

/// The Result section's gouges as the CLI report's lines; none for a
/// simulation that checks for none ([`checks_gouges`]).
#[must_use]
pub fn gouge_lines(project: &Project, built: &Built) -> Vec<String> {
    if !checks_gouges(built) {
        return Vec::new();
    }
    describe_gouges(
        project,
        &built.plan,
        &built.comparison,
        built.settings.gouges_mm,
    )
}

/// One operation's gouges (phase 7, capability 152).
#[derive(Debug, Clone, PartialEq)]
pub struct GougeRow {
    /// The operation that cut them; `None` when no one run of the plan
    /// did.
    pub op: Option<OperationId>,
    /// *Surface Rough · 2 places · 14.0 mm² · up to 0.8 mm*.
    pub text: String,
    /// The box round its places, from the bed to the stock's top: what
    /// a click on its line frames.
    pub bounds: Box3,
}

/// The gouges of `built` by the operation that cut them, in the
/// project's order of operations: their number, their area together
/// and the greatest depth below what must stay. Empty when there is
/// none, and when the simulation checks for none. The top face's, for
/// a stock cut from both sides.
#[must_use]
pub fn gouge_rows(project: &Project, strings: &Strings, built: &Built) -> Vec<GougeRow> {
    gouge_rows_on(project, strings, built, Face::Top)
}

/// [`gouge_rows`] of face `face`: where that side's runs cut below the
/// model as that face sees it. A row's box is in project space. None
/// for the bottom of a stock with one side.
#[must_use]
pub fn gouge_rows_on(
    project: &Project,
    strings: &Strings,
    built: &Built,
    face: Face,
) -> Vec<GougeRow> {
    let Some(side) = side(built, face) else {
        return Vec::new();
    };
    gouges_by_operation(side.plan, side.comparison)
        .into_iter()
        .map(|group| {
            // The plan's operation, by its id in the project as it is
            // now.
            let op = group.op_index.and_then(|index| {
                side.plan
                    .runs
                    .iter()
                    .find(|run| run.op_index == index)
                    .map(|run| run.op.clone())
            });
            let bounds = side
                .turn
                .map_or(group.bounds, |turn| bounds_turned(turn, group.bounds));
            let name = op
                .as_ref()
                .and_then(|id| project.operations.iter().find(|op| op.id() == id))
                .map_or_else(
                    || strings.get(StrKey::SimGougesNoOperation).to_owned(),
                    |op| op.name().to_owned(),
                );
            GougeRow {
                op,
                text: strings.fmt(
                    StrKey::SimGougesRow,
                    &[
                        ("name", &name),
                        ("count", &group.places.to_string()),
                        ("area", &describe_area(project, group.area_mm2)),
                        (
                            "depth",
                            &format!(
                                "{} {}",
                                crate::units::summary_text(group.depth_mm, project.display_units),
                                crate::units::suffix(project.display_units)
                            ),
                        ),
                    ],
                ),
                bounds: Box3 {
                    min: dc_geometry::Point3::new(bounds.min.x, bounds.min.y, 0.0),
                    max: dc_geometry::Point3::new(
                        bounds.max.x,
                        bounds.max.y,
                        side.finished.top_z_mm(),
                    ),
                },
            }
        })
        .collect()
}

/// What the step's summary line says of `built`'s gouges (phase 7,
/// capability 152, open question 5): *2 gouges*, the number of places,
/// or *No gouges.*; `None` for a simulation that checks for none.
#[must_use]
pub fn gouge_summary(strings: &Strings, built: &Built) -> Option<String> {
    if !checks_gouges(built) {
        return None;
    }
    let count = gouge_count(built);
    Some(if count == 0 {
        strings.get(StrKey::SimGougesNone).to_owned()
    } else {
        strings.fmt(StrKey::SimGougesSummary, &[("count", &count.to_string())])
    })
}

/// What the read-out says of the surface under the pointer (capability
/// 111): its X, Y and Z from the machine origin, in the project's units,
/// and the operation that cut there. `built` is the simulation shown,
/// whose board the point is on.
#[must_use]
pub fn readout(app: &App, built: Option<&Built>, hit: &Hit) -> String {
    let project = app.project();
    let strings = app.strings();
    let units = project.display_units;
    // The origin's preset, on the board shown.
    let board = built.map_or_else(
        || project.stock.clone(),
        |built| Stock {
            width_mm: built.plan.width_mm,
            height_mm: built.plan.height_mm,
            thickness_mm: Some(built.plan.thickness_mm),
            sides: project.stock.sides,
        },
    );
    let zero = project.origin.xy.point_mm(&board);
    let zero_z = match project.origin.z {
        OriginZ::StockTop => board.thickness_mm.unwrap_or(0.0),
        OriginZ::StockBottom => 0.0,
    };
    let at = strings.fmt(
        StrKey::SimViewReadout,
        &[
            ("x", &coordinate(hit.at.x - zero.x, units)),
            ("y", &coordinate(hit.at.y - zero.y, units)),
            ("z", &coordinate(hit.at.z - zero_z, units)),
        ],
    );
    let cut_by = hit
        .cut_by
        .and_then(|run| built?.plan.runs.get(usize::from(run)))
        .and_then(|run| project.operations.iter().find(|op| *op.id() == run.op));
    match cut_by {
        Some(operation) => strings.fmt(
            StrKey::SimViewReadoutCut,
            &[("at", &at), ("operation", operation.name())],
        ),
        None => at,
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "test code reports failure by panicking"
    )]

    use super::*;

    /// Capability 114: a row is ahead until the playback enters it, cut
    /// once it has left, and in between says how far; at the very start
    /// nothing is cut, and the moment between two rows belongs to the
    /// one before.
    #[test]
    fn a_row_is_ahead_cutting_or_done() {
        let span = (10.0, 30.0);
        assert_eq!(Reached::of(0.0, (0.0, 10.0)), Reached::Ahead);
        assert_eq!(Reached::of(5.0, span), Reached::Ahead);
        assert_eq!(Reached::of(10.0, span), Reached::Ahead);
        assert_eq!(Reached::of(10.0, (0.0, 10.0)), Reached::Done);
        assert_eq!(Reached::of(15.0, span), Reached::Cutting(0.25));
        assert_eq!(Reached::of(30.0, span), Reached::Done);
        assert_eq!(Reached::of(99.0, span), Reached::Done);
        // A run of no time at all is done once the playback is past it.
        assert_eq!(Reached::of(10.0, (10.0, 10.0)), Reached::Done);
    }

    #[test]
    fn the_clock_reads_minutes_and_seconds() {
        assert_eq!(clock(0.0), "00:00");
        assert_eq!(clock(190.4), "03:10");
        assert_eq!(clock(860.0), "14:20");
        assert_eq!(clock(3790.0), "1:03:10");
        assert_eq!(clock(-4.0), "00:00");
        assert_eq!(clock(f64::NAN), "00:00");
    }

    #[test]
    fn a_fraction_is_a_whole_percentage_that_never_reads_done_early() {
        assert_eq!(percent(0.0), "0");
        assert_eq!(percent(0.428), "42");
        assert_eq!(percent(0.999), "99");
        assert_eq!(percent(1.0), "100");
    }
}
