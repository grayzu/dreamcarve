// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the editor of a Surface Rough and a Surface Finish needs beyond
//! the table (`docs/specs/phase-7/functional.md`, capabilities 143 to
//! 146; design spec, "Visual design → Operations"; slice 12):
//!
//! - [`BUILT`], **the one place that says which of a Surface Finish's
//!   strategies and options are cut**. A strategy that is not is shown
//!   by the Strategy control as not available yet and cannot be chosen
//!   ([`unavailable`]); the rows of an option that is not are absent
//!   (`fields`' rules read the same flags). The slice that builds one
//!   sets its flag to `true` and its control and rows are there.
//! - the tools each kind is offered ([`cuts_with`]) and why
//!   ([`tools_note`]);
//! - the rows a choice of tool makes absent ([`absent`]): a scallop
//!   height without a ball to leave one, a stepover while the scallop
//!   height sets the spacing, a cleanup pass the tool cannot cut
//!   ([`cleanup_cut_by`], [`with_a_cleanup_its_tool_cuts`]);
//! - the spacing a scallop height comes to ([`scallop_note`]);
//! - a rough's stock-to-leave offer ([`leave_offer`]);
//! - a boundary's shapes ([`offered_shapes`], [`set_shapes`]);
//! - which instances a surface operation may target ([`accepts`]).

use dc_project::{
    Cleanup, FinishDirection, FinishStrategy, InstanceId, Operation, Project, SurfaceFinishOp,
    Tool, ToolKind, Units,
};
use serde_json::Value;

use super::fields::{self, FieldKind, Row};
use crate::command::Command;
use crate::error::CommandError;
use crate::strings::{StrKey, Strings};
use crate::units;

/// Which parts of a Surface Finish this build cuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Built {
    /// The Waterline strategy, with its Step-down and Adaptive rows
    /// (phase 7, slice 16).
    pub waterline: bool,
    /// The Constant scallop strategy (slice 17).
    pub constant_scallop: bool,
    /// Slope from and Slope to (slice 15).
    pub slope_range: bool,
    /// *After roughing*, the cleanup passes (slice 18, built).
    pub cleanup: bool,
}

/// What is built. `dc_cam::generate_surface_finish` refuses the rest by
/// name, so the editor does not offer it: set a flag here in the slice
/// that makes the generator cut it, and nowhere else.
pub const BUILT: Built = Built {
    waterline: true,
    constant_scallop: true,
    slope_range: true,
    cleanup: true,
};

/// The strategies in the order the Strategy control shows them, which is
/// [`fields::FINISH_STRATEGIES`]' order.
pub const STRATEGIES: [FinishStrategy; 3] = [
    FinishStrategy::Parallel,
    FinishStrategy::Waterline,
    FinishStrategy::ConstantScallop,
];

impl Built {
    /// Whether `strategy` is cut.
    #[must_use]
    pub const fn strategy(self, strategy: FinishStrategy) -> bool {
        match strategy {
            FinishStrategy::Parallel => true,
            FinishStrategy::Waterline => self.waterline,
            FinishStrategy::ConstantScallop => self.constant_scallop,
        }
    }
}

/// Why option `index` of `row` cannot be chosen, when it cannot: a
/// Surface Finish's strategy whose cutting is not built ([`BUILT`]).
/// `None` for every option that can be.
#[must_use]
pub fn unavailable(row: &Row, index: usize) -> Option<StrKey> {
    let FieldKind::Strategy(_) = row.kind else {
        return None;
    };
    let strategy = STRATEGIES.get(index)?;
    (!BUILT.strategy(*strategy)).then_some(StrKey::EditorStrategyNotYet)
}

/// The options of `row` that `op` is offered, by their index among
/// the row's options: every one, but for the Direction of a Waterline
/// and of a Constant scallop, which have no *Both ways* (a ring round
/// the model, and a pass along the surface, are each cut one way; the
/// generator refuses it). A choice not offered is not shown and cannot
/// be chosen; a record that holds one shows none chosen.
#[must_use]
pub fn offered(row: &Row, op: &Operation) -> Vec<usize> {
    let count = row.kind.options().map_or(0, <[_]>::len);
    let one_way = |record: &Value| {
        fields::is_built_waterline(record)
            || (BUILT.constant_scallop && record["strategy"] == "constant_scallop")
    };
    let ring = matches!(op, Operation::SurfaceFinish(_))
        && row.key == "direction"
        && fields::record(op).is_ok_and(|record| one_way(&record));
    (0..count)
        .filter(|&index| {
            !ring
                || row
                    .kind
                    .options()
                    .and_then(|options| options.get(index))
                    .is_none_or(|option| option.tag != "both_ways")
        })
        .collect()
}

/// `op` with a direction its strategy cuts: a Surface Finish switched
/// to Waterline or Constant scallop while set to *Both ways*, which
/// neither offers ([`offered`]) and the generator refuses, is set to
/// Conventional, the default (capability 144); Climb and Conventional
/// stay. Any other operation is as it was. What choosing a strategy
/// writes, so the Direction row is never left with nothing chosen.
#[must_use]
pub fn with_a_ring_direction(op: Operation) -> Operation {
    match op {
        Operation::SurfaceFinish(finish)
            if finish.strategy != FinishStrategy::Parallel
                && finish.direction == FinishDirection::BothWays =>
        {
            Operation::SurfaceFinish(SurfaceFinishOp {
                direction: FinishDirection::Conventional,
                ..finish
            })
        }
        other => other,
    }
}

/// The help of `row` for `op`: the row's own, but for a Surface
/// Finish's Direction, which says what its strategy offers: a
/// Parallel's three directions, or a Waterline's or a Constant
/// scallop's two, with why there is no *Both ways* ([`offered`]).
#[must_use]
pub fn help_of(op: &Operation, row: &Row) -> StrKey {
    match op {
        Operation::SurfaceFinish(finish) if row.key == "direction" => match finish.strategy {
            FinishStrategy::Parallel => row.help,
            FinishStrategy::Waterline => StrKey::EditorFieldWaterlineDirectionHelp,
            FinishStrategy::ConstantScallop => StrKey::EditorFieldScallopDirectionHelp,
        },
        _ => row.help,
    }
}

/// The line under a Parallel Surface Finish's Direction when it lifts
/// between passes (both-ways addendum, capability 202): how long its
/// lifts take of its whole time, in whole minutes, from the toolpath it
/// already has ([`dc_job::lifting::lifting_hint`]); `None` when the hint
/// is not shown or the operation has no current toolpath.
#[must_use]
pub fn lifting_note(
    app: &crate::App,
    strings: &Strings,
    op: &Operation,
    settings: &dc_job::EstimateConfig,
) -> Option<String> {
    let result = app.generation().result(op.id())?;
    let toolpaths: Vec<&dc_job::Toolpath> = result.runs.iter().map(|r| &r.toolpath).collect();
    let lifts = dc_job::lifting::lifting_hint(op, &toolpaths, settings)?;
    Some(lifting_text(
        strings,
        lifts.lifting_s(settings),
        lifts.total_s(settings),
    ))
}

/// [`lifting_note`]'s line for lifts of `lifting_s` in `total_s`.
#[must_use]
pub fn lifting_text(strings: &Strings, lifting_s: f64, total_s: f64) -> String {
    let minutes = |s: f64| format!("{:.0}", (s / 60.0).round());
    strings.fmt(
        StrKey::EditorLiftingHint,
        &[
            ("lifting", &minutes(lifting_s)),
            ("total", &minutes(total_s)),
        ],
    )
}

/// One line saying what `strategy` does, under its card.
#[must_use]
pub const fn strategy_caption(strategy: FinishStrategy) -> StrKey {
    match strategy {
        FinishStrategy::Parallel => StrKey::EditorStrategyParallel,
        FinishStrategy::Waterline => StrKey::EditorStrategyWaterline,
        FinishStrategy::ConstantScallop => StrKey::EditorStrategyConstantScallop,
    }
}

/// Whether `op`, a surface operation, cuts with a tool of `cutter`'s
/// type (capabilities 143 and 144): a Surface Rough with an end mill or
/// a ball nose, a Surface Finish with those, a tapered ball nose or a
/// V-bit. `true` for every other kind of operation, which this does not
/// decide.
#[must_use]
pub const fn cuts_with(op: &Operation, cutter: &ToolKind) -> bool {
    match op {
        Operation::SurfaceRough(_) => matches!(cutter, ToolKind::EndMill | ToolKind::BallNose),
        Operation::SurfaceFinish(_) => matches!(
            cutter,
            ToolKind::EndMill
                | ToolKind::BallNose
                | ToolKind::TaperedBallNose { .. }
                | ToolKind::VBit { .. }
        ),
        _ => true,
    }
}

/// Why the Tool row's picker lists only some of the project's tools for
/// `op`: the sentence its popover ends with. `None` for a kind that is
/// offered every tool.
#[must_use]
pub const fn tools_note(op: &Operation) -> Option<StrKey> {
    match op {
        Operation::SurfaceRough(_) => Some(StrKey::EditorToolsForSurfaceRough),
        Operation::SurfaceFinish(_) => Some(StrKey::EditorToolsForSurfaceFinish),
        _ => None,
    }
}

/// The radius of the ball `tool` leaves a scallop with, mm: a ball
/// nose's, or a tapered ball nose's tip. `None` for a tool with no ball.
#[must_use]
pub fn ball_radius_mm(tool: &Tool) -> Option<f64> {
    match tool.cutter {
        ToolKind::BallNose => Some(tool.diameter_mm / 2.0),
        ToolKind::TaperedBallNose { .. } => tool.tip_radius_mm(),
        ToolKind::EndMill | ToolKind::VBit { .. } | ToolKind::Engraver | ToolKind::Drill => None,
    }
    .filter(|radius_mm| radius_mm.is_finite() && *radius_mm > 0.0)
}

/// The tool Surface Finish `finish` cuts with, when the project has it.
fn tool_of<'p>(project: &'p Project, finish: &SurfaceFinishOp) -> Option<&'p Tool> {
    project.tools.iter().find(|t| t.id == finish.tool)
}

/// The cleanup passes after roughing `tool` cuts (capability 146; the
/// generator's rule, `dc_cam`'s `SurfaceCleanupCutter`): an end mill
/// both, a ball nose the walls (its floor pass would leave scallops,
/// which the finish is for), any other cutter neither (a V-bit's and a
/// tapered ball nose's clearance is their shank's). Both for a tool the
/// project does not have, which validation names.
#[must_use]
pub fn cleanup_cut_by(tool: Option<&Tool>) -> Cleanup {
    match tool.map(|tool| &tool.cutter) {
        None | Some(ToolKind::EndMill) => Cleanup {
            walls: true,
            floors: true,
        },
        Some(ToolKind::BallNose) => Cleanup {
            walls: true,
            floors: false,
        },
        Some(_) => Cleanup {
            walls: false,
            floors: false,
        },
    }
}

/// `op` asking for no cleanup pass its tool, among `tools`, cannot cut
/// ([`cleanup_cut_by`]): what switching *After roughing* on and choosing
/// a tool write, in the same command and undo step, so a ball nose's
/// cleanup asks for the walls alone and the generator does not refuse
/// the finish for its floors. A cleanup left with neither pass is none.
/// Any other operation is as it was.
#[must_use]
pub fn with_a_cleanup_its_tool_cuts(tools: &[Tool], op: Operation) -> Operation {
    let Operation::SurfaceFinish(finish) = op else {
        return op;
    };
    let Some(asked) = finish.cleanup else {
        return Operation::SurfaceFinish(finish);
    };
    let cuts = cleanup_cut_by(tools.iter().find(|t| t.id == finish.tool));
    let kept = Cleanup {
        walls: asked.walls && cuts.walls,
        floors: asked.floors && cuts.floors,
    };
    Operation::SurfaceFinish(SurfaceFinishOp {
        cleanup: (kept.walls || kept.floors).then_some(kept),
        ..finish
    })
}

/// Whether `row` of `op` is absent because of what `op` cuts with
/// (capability 144; the design's "fields a strategy does not use are
/// absent, not disabled"):
///
/// - a Surface Finish's **Scallop height**, while its tool has no ball
///   and it holds none. A height a file still holds for such a tool
///   shows, with the generator's warning that it does nothing, so it
///   can be cleared: the panel never hides a value that is set.
/// - its **Stepover**, while the scallop height sets the spacing: a
///   height is set and the tool has a ball.
/// - its cleanup's **Walls** and **Floors**, each while the tool cannot
///   cut that pass and it is off ([`cleanup_cut_by`]): a ball nose is
///   not offered Floors; and ***After roughing*** itself, off, for a
///   tool that cuts neither. A pass a file still asks for shows, so it
///   can be cleared, with the generator's refusal on the operation.
///
/// - *Past the edge line*, of both surface kinds, where it is not read
///   and is 0.
/// - A carve's models on the surface, with one model in the project.
///
/// - A Profile's tab request's rows in a two-sided project that has none
///   to show: its tabs are the shapes', placed once (twins-and-through
///   capability 235). The request's own row stays, to say so.
///
/// `false` for every other row, and for every other kind.
#[must_use]
pub fn absent(project: &Project, op: &Operation, row: &Row) -> bool {
    if let Operation::Profile(profile) = op
        && project.stock.sides.is_two()
        && profile.tabs.is_none()
        && row.key.starts_with("tabs.")
    {
        return true;
    }
    // A carve's models, with one model to name, are implied
    // (carved-inlay addendum, capability 213).
    if matches!(row.kind, FieldKind::ModelList) {
        return !super::carved::picks_models(project);
    }
    if row.key == "past_edge_mm" {
        return !past_edge_shown(project, op);
    }
    let Operation::SurfaceFinish(finish) = op else {
        return false;
    };
    let tool = tool_of(project, finish);
    let ball = tool.and_then(ball_radius_mm).is_some();
    let cuts = cleanup_cut_by(tool);
    let asked = finish.cleanup;
    match row.key {
        "scallop_height_mm" => !ball && finish.scallop_height_mm.is_none(),
        "step_over_fraction" => ball && finish.scallop_height_mm.is_some(),
        "cleanup" => !cuts.walls && !cuts.floors && asked.is_none(),
        "cleanup.walls" => !cuts.walls && !asked.is_some_and(|c| c.walls),
        "cleanup.floors" => !cuts.floors && !asked.is_some_and(|c| c.floors),
        _ => false,
    }
}

/// Whether a surface operation's *Past the edge line* row is shown
/// (two-sided functional spec, capability 162; slice 34): in a two-sided
/// project with the boundary *To the model's edge*, which is where it is
/// read, and wherever it is not 0, so validation's problem there
/// (`past_edge_needs_model_edge`, `bottom_side_in_one_sided`) can be read
/// and cleared at the field. A one-sided project's operation at 0 has
/// no such row.
fn past_edge_shown(project: &Project, op: &Operation) -> bool {
    let (boundary, past_edge_mm) = match op {
        Operation::SurfaceRough(rough) => (&rough.boundary, rough.past_edge_mm),
        Operation::SurfaceFinish(finish) => (&finish.boundary, finish.past_edge_mm),
        _ => return false,
    };
    // 0 told exactly, as the file tells it (format 33).
    past_edge_mm.classify() != std::num::FpCategory::Zero
        || (project.stock.sides.is_two() && matches!(boundary, dc_project::Boundary::ToModelEdge))
}

/// The line under a Surface Finish's Scallop height: the spacing of the
/// passes that height comes to with its tool, in the project's units
/// (`0.63 mm between passes`), as the generator spaces them
/// ([`dc_job::scallop_spacing_mm`]). `None` while no
/// height is set, the tool has no ball, or the height sets no spacing
/// (validation and the generator then say why).
#[must_use]
pub fn scallop_note(project: &Project, strings: &Strings, op: &Operation) -> Option<String> {
    let Operation::SurfaceFinish(finish) = op else {
        return None;
    };
    let spacing_mm =
        dc_job::scallop_spacing_mm(tool_of(project, finish)?, finish.scallop_height_mm?)?;
    crate::tools::between_passes(strings, spacing_mm, project.display_units)
}

/// Why a Waterline's Step-down field is not typed in while a ball
/// nose's scallop height sets the step-down, with the step-down it
/// sets: the field's tooltip and help then (the book's writer's
/// finding; as the Stepover gives way to the scallop height's spacing).
/// The field shows that step-down in its place
/// ([`super::placeholder`]) and is read-only. `None` while the field or
/// the tool's step-down is used.
#[must_use]
pub fn step_down_set_by_scallop(
    project: &Project,
    strings: &Strings,
    op: &Operation,
) -> Option<String> {
    let row = fields::rows(op)
        .into_iter()
        .find(|row| row.key == "step_down_mm")?;
    let text = super::scallop_step_down_text(project, op, row)?;
    Some(strings.fmt(StrKey::EditorScallopStepDownHelp, &[("value", &text)]))
}

/// A value the editor offers and does not set: what it says, the
/// button that takes it, and the one command taking it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// The sentence: why, and from what.
    pub text: String,
    /// The button's label, which names the value: *Leave 0.32 mm*.
    pub action: String,
    /// The one undo step taking it is.
    pub command: Command,
}

/// The share of a finish tool's radius a rough is offered to leave
/// (capability 143: "the finish tool's radius ÷ 5").
pub const LEAVE_SHARE: f64 = 0.2;

/// A Surface Rough's stock-to-leave offer (capability 143; the design's
/// "Visual design → Operations"): while both of its stocks to leave are
/// 0 and a Surface Finish after it in the list cuts one of its models
/// with a tool of a known diameter, a fifth of that tool's radius, for
/// both. It changes nothing until taken; taken, it is one
/// `UpdateOperation` setting both. `None` in every other case, and for
/// every other kind.
#[must_use]
pub fn leave_offer(project: &Project, strings: &Strings, op: &Operation) -> Option<Offer> {
    let Operation::SurfaceRough(rough) = op else {
        return None;
    };
    if rough.leave_radial_mm != 0.0 || rough.leave_axial_mm != 0.0 {
        return None;
    }
    let (finish, tool) = project
        .operations
        .iter()
        .skip_while(|other| other.id() != op.id())
        .skip(1)
        .filter_map(|other| match other {
            Operation::SurfaceFinish(finish)
                if finish.targets.iter().any(|t| rough.targets.contains(t)) =>
            {
                Some(finish)
            }
            _ => None,
        })
        .find_map(|finish| {
            let tool = tool_of(project, finish)?;
            (tool.diameter_mm.is_finite() && tool.diameter_mm > 0.0).then_some((finish, tool))
        })?;
    let leave_mm = tool.diameter_mm / 2.0 * LEAVE_SHARE;
    let mut next = rough.clone();
    next.leave_radial_mm = leave_mm;
    next.leave_axial_mm = leave_mm;
    let value = length(leave_mm, project.display_units);
    Some(Offer {
        text: strings.fmt(
            StrKey::EditorLeaveOffer,
            &[
                ("value", &value),
                ("finish", &finish.name),
                ("tool", &tool.name),
            ],
        ),
        action: strings.fmt(StrKey::EditorLeaveOfferTake, &[("value", &value)]),
        command: Command::UpdateOperation(Operation::SurfaceRough(next)),
    })
}

/// `value_mm` as a shown length with its unit.
fn length(value_mm: f64, display: Units) -> String {
    format!(
        "{} {}",
        units::summary_text(value_mm, display),
        units::suffix(display)
    )
}

/// Whether instance `id` of `project` is a model's.
#[must_use]
pub fn is_model(project: &Project, id: &InstanceId) -> bool {
    project
        .instances
        .iter()
        .find(|instance| instance.id == *id)
        .and_then(|instance| project.definitions.get(&instance.definition))
        .is_some_and(|definition| definition.model.is_some())
}

/// The name of instance `id`, or the id itself for one the project
/// does not have.
fn name_of<'p>(project: &'p Project, id: &'p InstanceId) -> &'p str {
    project
        .instances
        .iter()
        .find(|instance| instance.id == *id)
        .map_or(id.as_str(), |instance| instance.name.as_str())
}

/// Whether `op` may target every one of `ids` (capability 148: a surface
/// operation cuts models): always, for another kind.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] at `targets`, naming the first of
/// `ids` that is not a model's instance, for a Surface Rough or a
/// Surface Finish.
pub fn accepts(
    project: &Project,
    strings: &Strings,
    op: &Operation,
    ids: &[InstanceId],
) -> Result<(), CommandError> {
    if !matches!(op, Operation::SurfaceRough(_) | Operation::SurfaceFinish(_)) {
        return Ok(());
    }
    match ids.iter().find(|id| !is_model(project, id)) {
        None => Ok(()),
        Some(id) => Err(CommandError::FieldRefused {
            field: "targets".to_owned(),
            reason: not_a_model(project, strings, id),
        }),
    }
}

/// Why instance `id` is no target of a surface operation, in words.
#[must_use]
pub fn not_a_model(project: &Project, strings: &Strings, id: &InstanceId) -> String {
    strings.fmt(
        StrKey::EditorTargetsNotModel,
        &[("name", name_of(project, id))],
    )
}

/// Whether every outline of instance `id` is closed, and it has one.
fn is_closed(project: &Project, id: &InstanceId) -> bool {
    project
        .instances
        .iter()
        .find(|instance| instance.id == *id)
        .and_then(|instance| project.definitions.get(&instance.definition))
        .is_some_and(|definition| {
            !definition.profiles.is_empty()
                && definition
                    .profiles
                    .iter()
                    .all(dc_geometry::Polyline::is_closed)
        })
}

/// The shapes a boundary's list offers (capability 145): the project's
/// instances that are drawn shapes (no model's, no construction
/// geometry) with every outline closed, in file order, by id and name.
/// A hidden or a locked shape is offered: neither flag stops an
/// operation cutting.
#[must_use]
pub fn offered_shapes(project: &Project) -> Vec<(InstanceId, String)> {
    project
        .instances
        .iter()
        .filter(|instance| !instance.construction)
        .filter(|instance| !is_model(project, &instance.id))
        .filter(|instance| is_closed(project, &instance.id))
        .map(|instance| (instance.id.clone(), instance.name.clone()))
        .collect()
}

/// The shapes `row`, a boundary's list, holds in `op`, as the file
/// lists them; empty for any other row.
#[must_use]
pub fn shapes(op: &Operation, row: &Row) -> Vec<InstanceId> {
    if !matches!(row.kind, FieldKind::ShapeList) {
        return Vec::new();
    }
    fields::record(op)
        .ok()
        .and_then(|record| fields::get(&record, row.key).cloned())
        .and_then(|value| {
            value.as_array().map(|ids| {
                ids.iter()
                    .filter_map(Value::as_str)
                    .map(InstanceId::new)
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// What a boundary's list shows as chosen: *None*, the one shape's
/// name, or `2 shapes · frame, moat`. A listed shape the project no
/// longer has shows by its id, which validation marks.
#[must_use]
pub fn shapes_text(project: &Project, strings: &Strings, op: &Operation, row: &Row) -> String {
    let ids = shapes(op, row);
    let names: Vec<&str> = ids.iter().map(|id| name_of(project, id)).collect();
    match names.as_slice() {
        [] => strings.get(StrKey::EditorShapesNone).to_owned(),
        [one] => (*one).to_owned(),
        many => strings.fmt(
            StrKey::EditorTargetsMany,
            &[
                ("count", &many.len().to_string()),
                ("names", &many.join(", ")),
            ],
        ),
    }
}

/// `row`, a boundary's list, holding `ids`, each once and in order, as
/// one command; `None` when it holds them already.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the row is no list of shapes;
/// when one of `ids` is not a shape of the project, is a model, or has
/// an open path (capability 148: only a closed outline has an inside),
/// naming it; and when the file refuses the record. Nothing is written
/// then: the list stays as it was.
pub fn set_shapes(
    project: &Project,
    strings: &Strings,
    op: &Operation,
    row: &Row,
    ids: &[InstanceId],
) -> Result<Option<Command>, CommandError> {
    let refused = |reason: String| CommandError::FieldRefused {
        field: row.key.to_owned(),
        reason,
    };
    if !matches!(row.kind, FieldKind::ShapeList) {
        return Err(refused("it does not list shapes".to_owned()));
    }
    let mut list: Vec<InstanceId> = Vec::with_capacity(ids.len());
    for id in ids {
        let name = [("name", name_of(project, id))];
        if !project.instances.iter().any(|instance| instance.id == *id) {
            return Err(refused(strings.fmt(StrKey::EditorShapesUnknown, &name)));
        }
        if is_model(project, id) {
            return Err(refused(strings.fmt(StrKey::EditorShapesModel, &name)));
        }
        if !is_closed(project, id) {
            return Err(refused(strings.fmt(StrKey::EditorShapesOpen, &name)));
        }
        if !list.contains(id) {
            list.push(id.clone());
        }
    }
    if shapes(op, row) == list {
        return Ok(None);
    }
    let value = Value::Array(list.iter().map(|id| Value::from(id.as_str())).collect());
    fields::set(op, row.key, value).map(|next| Some(Command::UpdateOperation(next)))
}

/// A tick on shape `id` in `row`'s list: in when it was out, at the
/// end; out when it was in.
///
/// # Errors
///
/// As [`set_shapes`].
pub fn toggle_shape(
    project: &Project,
    strings: &Strings,
    op: &Operation,
    row: &Row,
    id: &InstanceId,
) -> Result<Option<Command>, CommandError> {
    let mut list = shapes(op, row);
    if list.contains(id) {
        list.retain(|other| other != id);
    } else {
        list.push(id.clone());
    }
    set_shapes(project, strings, op, row, &list)
}
