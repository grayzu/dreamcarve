// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The operation editor's model (`docs/specs/phase-4/design.md`,
//! "Architecture → The editors"; functional spec, capabilities 66 to 68;
//! mock-up `05-operation-profile.svg`): the table of rows
//! ([`fields`]), what each row shows (its text, the tool's value as a
//! placeholder, the choice made, the file's located message), and the
//! command each edit is. Every edit is one `UpdateOperation` with the
//! whole record, built by [`fields::set`]; an edit that changes nothing is
//! no command, so leaving a field untouched is no undo step. The shell
//! draws the rows and runs the commands; nothing here holds state.
//!
//! A typed value shows in the project's display units and parses what the
//! file accepts ([`crate::units`]); a percentage is the file's fraction
//! times 100. An empty field is `null` where the file allows it; where the
//! value is the tool's while `null` (step-down, stepover, pitch), the
//! field shows `tool's: 3 mm` in grey and ⟲ writes `null` again.
//!
//! Every read and edit is of a [`Slot`]: a row at its key path in the
//! record. An operation's own row is at its key (`depth_mm`); a row of one
//! item of a list is at the item's (a clearing pass's `clearing[1].tool`,
//! slice 13, #542), so a list's items are edited by the same functions and
//! drawn by the same renderers. The free functions are the [`Slot::of`]
//! case.
//!
//! A Photo V-Carve carves a picture, not shapes (slice 15, #544): its
//! Picture row ([`Row::picks_picture`]) offers the project's pictures
//! ([`offered_pictures`]), shows the one carved ([`picture_text`]) and
//! writes the one chosen ([`set_picture`]).
//!
//! An Inlay's male band may end at a drawn edge (phase 3's capability
//! 49f, format 26): its Boundary row ([`Row::picks_boundary`]) offers the
//! shapes validation takes as one ([`offered_boundaries`]) under *None*,
//! which leaves the band the design grown by the margin, shows what the
//! file lists ([`boundary_text`]) and writes the choice
//! ([`set_boundary`]).

pub mod carved;
pub mod clearing;
pub mod depth;
pub mod fields;
mod set;
pub mod summary;
pub mod surface;
pub mod targets;

use dc_project::Depth;
use std::borrow::Cow;

use dc_geometry::Point;
use dc_job::{Finding, Tier};
use dc_project::{
    Bitmap, BitmapId, Board, DrillCycle, INLAY_MIN_PLUG_BASE_MM, InstanceId, Operation,
    OperationId, Problem, Project, Tool, ToolId, ToolKind, Units,
};
use serde_json::{Value, json};

pub use fields::{ChoiceOption, FieldKind, Group, Row, StockDefault, ToolDefault, Unit};

use crate::app::App;
use crate::command::Command;
use crate::error::CommandError;
use crate::problems::Problems;
use crate::project::FieldStatus;
use crate::strings::{StrKey, Strings};
use crate::units;

/// `number` with up to four decimals and no trailing zeros.
fn plain(number: f64) -> String {
    units::field_text(number, Units::Mm)
}

/// `row`'s unit as its field draws it after the value (`mm`, `°`, `%`).
#[must_use]
pub const fn unit_suffix(row: &Row, units: Units) -> &'static str {
    match row.unit() {
        Unit::None => "",
        Unit::Length => units::suffix(units),
        Unit::Rate => units::rate_suffix(units),
        Unit::Degrees => "°",
        Unit::Percent => "%",
        Unit::Seconds => "s",
    }
}

/// `value`, a number of `row`'s kind, as its field shows it in `units`.
fn number_text(row: &Row, value: f64, units: Units) -> String {
    match row.kind {
        FieldKind::Length
        | FieldKind::SwitchedLength
        | FieldKind::LengthList
        | FieldKind::CountersinkDepth => units::field_text(value, units),
        FieldKind::Rate => plain(units::to_display(value, units)),
        FieldKind::Percentage => plain(value * 100.0),
        _ => plain(value),
    }
}

/// A number typed into a field whose unit is `suffix`, the suffix allowed.
fn parse_plain(text: &str, suffix: &str) -> Result<f64, CommandError> {
    let resolved = crate::formula::typed_decimal(text)?;
    let trimmed = resolved.trim();
    let bare = trimmed.strip_suffix(suffix).unwrap_or(trimmed).trim();
    let refused = |reason: String| CommandError::NotAQuantity {
        text: text.to_owned(),
        reason,
    };
    if bare.contains(',') {
        return Err(refused("use a dot for decimals".to_owned()));
    }
    let value: f64 = bare
        .parse()
        .map_err(|_| refused(format!("`{trimmed}` is not a number")))?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(refused(format!("`{trimmed}` is not a finite number")))
    }
}

/// `text` typed into a field of `row`'s kind at `key` as the file's
/// value: `null` for an empty field.
fn parse(project: &Project, row: &Row, key: &str, text: &str) -> Result<Value, CommandError> {
    let units = project.display_units;
    let trimmed = text.trim();
    // A note is written as typed, trimmed; validation holds its length.
    if matches!(row.kind, FieldKind::Note) {
        return Ok(Value::from(trimmed));
    }
    if matches!(row.kind, FieldKind::LengthList) {
        // Commas separate the values, as the park point's X, Y does; a
        // decimal comma is refused by each value's own parse.
        return trimmed
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(|part| units::parse_length_mm(part, units).map(Value::from))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array);
    }
    if trimmed.is_empty() {
        return Ok(Value::Null);
    }
    Ok(match row.kind {
        FieldKind::Length | FieldKind::SwitchedLength => {
            Value::from(units::parse_length_mm(text, units)?)
        }
        FieldKind::Rate => Value::from(units::parse_rate_mm_min(text, units)?),
        FieldKind::Angle => Value::from(parse_plain(text, "°")?),
        FieldKind::Percentage => Value::from(parse_plain(text, "%")? / 100.0),
        FieldKind::Seconds => Value::from(parse_plain(text, "s")?),
        FieldKind::Count => {
            let resolved = crate::formula::typed_decimal(text)?;
            let trimmed = resolved.trim();
            let count: u64 = trimmed.parse().map_err(|_| CommandError::NotAQuantity {
                text: text.to_owned(),
                reason: format!("`{trimmed}` is not a whole number"),
            })?;
            Value::from(count)
        }
        _ => {
            return Err(CommandError::FieldRefused {
                field: key.to_owned(),
                reason: "it is not typed".to_owned(),
            });
        }
    })
}

/// A row at its key path in an operation's record: the operation's own
/// field (`depth_mm`, [`Slot::of`]), or a field of one item of a list row
/// (a clearing pass's `clearing[1].tool`, [`Slot::item`]). What the row
/// shows and every edit of it are read and written at that path.
#[derive(Debug, Clone)]
pub struct Slot<'r> {
    /// The row: its kind, label, help and unit.
    pub row: &'r Row,
    /// Its key path in the record.
    key: Cow<'r, str>,
}

impl<'r> From<&'r Row> for Slot<'r> {
    fn from(row: &'r Row) -> Self {
        Self::of(row)
    }
}

impl<'r> Slot<'r> {
    /// An operation's own row, at its key.
    #[must_use]
    pub fn of(row: &'r Row) -> Self {
        Self {
            row,
            key: Cow::Borrowed(row.key),
        }
    }

    /// `row` of item `index` of the list at `list`'s key: its path is
    /// `<list>[<index>].<row>`, as validation names it.
    #[must_use]
    pub fn item(list: &Row, index: usize, row: &'r Row) -> Self {
        Self {
            row,
            key: Cow::Owned(format!("{}[{index}].{}", list.key, row.key)),
        }
    }

    /// Its key path in the record: also its egui id's, with the
    /// operation's id, so a row keeps its id however the layout moves.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Whether it applies to `record`: its path is there, and its row's
    /// rule holds.
    #[must_use]
    pub fn applies_to(&self, record: &Value) -> bool {
        fields::get(record, &self.key).is_some() && self.row.applies.is_none_or(|rule| rule(record))
    }

    /// The value at its path of `op`, `None` when the record lacks it.
    fn value(&self, op: &Operation) -> Option<Value> {
        fields::get(&fields::record(op).ok()?, &self.key).cloned()
    }

    /// `op` with `value` at its path as a command, or `None` when that is
    /// what it holds.
    fn update(&self, op: &Operation, value: Value) -> Result<Option<Command>, CommandError> {
        if self.value(op).as_ref() == Some(&value) {
            return Ok(None);
        }
        fields::set(op, &self.key, value).map(|next| Some(Command::UpdateOperation(next)))
    }

    /// [`value_text`].
    #[must_use]
    pub fn value_text(&self, project: &Project, op: &Operation) -> String {
        let number = |value: &Value| {
            value
                .as_f64()
                .map(|v| number_text(self.row, v, project.display_units))
                .unwrap_or_default()
        };
        // A depth from the stock shows what it resolves to (S32): the
        // choice itself is the muted prefix the panel draws.
        if self.key == depth::KEY
            && matches!(self.value(op), Some(Value::String(_) | Value::Object(_)))
        {
            return depth::shown_mm(project, op)
                .map(|value_mm| number_text(self.row, value_mm, project.display_units))
                .unwrap_or_default();
        }
        match self.value(op) {
            Some(value @ Value::Number(_)) => number(&value),
            Some(Value::String(text)) => text,
            Some(Value::Array(values)) => values.iter().map(number).collect::<Vec<_>>().join(", "),
            _ => String::new(),
        }
    }

    /// [`placeholder`].
    #[must_use]
    pub fn placeholder(
        &self,
        project: &Project,
        strings: &Strings,
        op: &Operation,
    ) -> Option<String> {
        // A Waterline's step-down that a scallop height sets is what the
        // field stands for, set or not: the panel shows it in the
        // field's place, read-only.
        if self.key == "step_down_mm"
            && let Some(text) = scallop_step_down_text(project, op, self.row)
        {
            return Some(strings.fmt(StrKey::EditorScallopStepDown, &[("value", &text)]));
        }
        if !self.value(op)?.is_null() {
            return None;
        }
        if let Some(stock) = self.row.stock_default {
            let value = number_text(self.row, stock.of(&project.stock), project.display_units);
            return Some(strings.fmt(StrKey::EditorStockValue, &[("value", &value)]));
        }
        let default = self.row.tool_default?;
        let tool = project.tools.iter().find(|t| t.id == *op.tool());
        let Some(value) = tool.and_then(|t| default.of(t)) else {
            return Some(strings.get(StrKey::EditorToolsUnset).to_owned());
        };
        let units = project.display_units;
        let text = format!(
            "{} {}",
            number_text(self.row, value, units),
            unit_suffix(self.row, units)
        );
        Some(strings.fmt(StrKey::EditorToolsValue, &[("value", text.trim_end())]))
    }

    /// [`commit_text`].
    ///
    /// # Errors
    ///
    /// As [`commit_text`].
    pub fn commit_text(
        &self,
        project: &Project,
        op: &Operation,
        text: &str,
    ) -> Result<Option<Command>, CommandError> {
        // The depth's words, read before the sums (capability 196).
        let worded = if self.key == depth::KEY && matches!(self.row.kind, FieldKind::Length) {
            depth::typed_value(project, op, text)?
        } else {
            None
        };
        let value = match worded {
            Some(value) => value,
            None => parse(project, self.row, &self.key, text)?,
        };
        let empty = value.is_null();
        self.update(op, value).map_err(|e| {
            if empty {
                CommandError::NotAQuantity {
                    text: text.to_owned(),
                    reason: "nothing was typed".to_owned(),
                }
            } else {
                e
            }
        })
    }

    /// [`choice`].
    #[must_use]
    pub fn choice(&self, op: &Operation) -> Option<usize> {
        let options = self.row.kind.options()?;
        let value = self.value(op)?;
        let tag = fields::tag_of(&value)?;
        options.iter().position(|o| o.tag == tag)
    }

    /// [`choose`].
    ///
    /// # Errors
    ///
    /// As [`choose`].
    pub fn choose(
        &self,
        project: &Project,
        op: &Operation,
        index: usize,
    ) -> Result<Option<Command>, CommandError> {
        let Some(options) = self.row.kind.options() else {
            return Err(CommandError::FieldRefused {
                field: self.key.to_string(),
                reason: "it is not a choice".to_owned(),
            });
        };
        let option = options
            .get(index)
            .ok_or_else(|| CommandError::FieldRefused {
                field: self.key.to_string(),
                reason: format!("it has no option {index}"),
            })?;
        if self.choice(op) == Some(index) {
            return Ok(None);
        }
        // A strategy the generator does not cut yet is never written,
        // nor a choice the operation is not offered.
        if surface::unavailable(self.row, index).is_some()
            || !surface::offered(self.row, op).contains(&index)
        {
            return Err(CommandError::FieldRefused {
                field: self.key.to_string(),
                reason: format!("`{}` is not available yet", option.tag),
            });
        }
        // A choice that leaves another row with a choice it no longer
        // offers changes that row too, in the same step.
        self.update(op, option.value(project)).map(|command| {
            command.map(|command| match command {
                Command::UpdateOperation(next) => {
                    Command::UpdateOperation(surface::with_a_ring_direction(next))
                }
                other => other,
            })
        })
    }

    /// [`checked`].
    #[must_use]
    pub fn checked(&self, op: &Operation) -> bool {
        self.value(op).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    /// [`set_checked`].
    ///
    /// # Errors
    ///
    /// As [`set_checked`].
    pub fn set_checked(&self, op: &Operation, on: bool) -> Result<Option<Command>, CommandError> {
        self.update(op, Value::Bool(on))
    }

    /// [`switched`].
    #[must_use]
    pub fn switched(&self, op: &Operation) -> bool {
        // A V-Carve's surface is on while it names a model.
        if matches!(self.row.kind, FieldKind::SurfaceSwitch) {
            return !carved::models(op, self.row).is_empty();
        }
        self.value(op).is_some_and(|v| !v.is_null())
    }

    /// [`switch`].
    ///
    /// # Errors
    ///
    /// As [`switch`].
    pub fn switch(
        &self,
        project: &Project,
        op: &Operation,
        on: bool,
    ) -> Result<Option<Command>, CommandError> {
        let value = match (self.row.kind, self.row.kind.switch_template()) {
            // On writes nothing until a length is typed (S20).
            (FieldKind::SwitchedLength, _) if on => return Ok(None),
            (FieldKind::SwitchedLength, _) => Value::Null,
            // On the model's surface (carved-inlay addendum, capability
            // 205): the models under the design, or none.
            (FieldKind::SurfaceSwitch, _) => {
                if self.switched(op) == on {
                    return Ok(None);
                }
                let models = if on {
                    carved::models_under(project, op)
                } else {
                    Vec::new()
                };
                Value::Array(models.iter().map(|m| Value::from(m.as_str())).collect())
            }
            (_, Some(template)) => {
                if self.switched(op) == on {
                    return Ok(None);
                }
                let mut value = if on { template(project) } else { Value::Null };
                // An Inlay's surface names the models under its design.
                if let Some(models) = value.get_mut("models").filter(|_| self.key == "surface") {
                    *models = Value::Array(
                        carved::models_under(project, op)
                            .iter()
                            .map(|m| Value::from(m.as_str()))
                            .collect(),
                    );
                }
                value
            }
            (_, None) => {
                return Err(CommandError::FieldRefused {
                    field: self.key.to_string(),
                    reason: "it is not a switch".to_owned(),
                });
            }
        };
        // A cleanup switched on asks for the passes its tool cuts.
        Ok(self.update(op, value)?.and_then(|command| match command {
            Command::UpdateOperation(next) => {
                let next = surface::with_a_cleanup_its_tool_cuts(&project.tools, next);
                (next != *op).then_some(Command::UpdateOperation(next))
            }
            other => Some(other),
        }))
    }

    /// [`can_reset`].
    #[must_use]
    pub fn can_reset(&self, op: &Operation) -> bool {
        (self.row.tool_default.is_some() || self.row.stock_default.is_some())
            && self.value(op).is_some_and(|v| !v.is_null())
    }

    /// [`reset`].
    ///
    /// # Errors
    ///
    /// As [`reset`].
    pub fn reset(&self, op: &Operation) -> Result<Option<Command>, CommandError> {
        if !self.can_reset(op) {
            return Ok(None);
        }
        self.update(op, Value::Null)
    }

    /// [`set_tool`].
    ///
    /// # Errors
    ///
    /// As [`set_tool`].
    pub fn set_tool(
        &self,
        project: &Project,
        op: &Operation,
        tool: &ToolId,
    ) -> Result<Option<Command>, CommandError> {
        // A cleanup pass the new tool cannot cut goes off with it.
        self.update(op, Value::from(tool.as_str())).map(|command| {
            command.map(|command| match command {
                Command::UpdateOperation(next) => Command::UpdateOperation(
                    surface::with_a_cleanup_its_tool_cuts(&project.tools, next),
                ),
                other => other,
            })
        })
    }

    /// The tool its value names, for a tool picker: the operation's, or
    /// a clearing pass's.
    #[must_use]
    pub fn tool<'p>(&self, project: &'p Project, op: &Operation) -> Option<&'p Tool> {
        let id = self.value(op)?;
        project
            .tools
            .iter()
            .find(|t| Some(t.id.as_str()) == id.as_str())
    }
}

/// The text `row`'s field shows for `op`: the value in the display units
/// with no unit, or empty for `null`.
#[must_use]
pub fn value_text(project: &Project, op: &Operation, row: &Row) -> String {
    Slot::of(row).value_text(project, op)
}

/// The step-down a Waterline's scallop height sets
/// ([`dc_job::scallop_step_down_mm`]) in the units of `row`, the
/// Step-down row, with its unit: `0.489 mm`. `None` while the scallop
/// height does not set it.
pub(crate) fn scallop_step_down_text(
    project: &Project,
    op: &Operation,
    row: &Row,
) -> Option<String> {
    let Operation::SurfaceFinish(finish) = op else {
        return None;
    };
    let tool = project.tools.iter().find(|t| t.id == finish.tool)?;
    let step_down_mm = dc_job::scallop_step_down_mm(tool, finish)?;
    let units = project.display_units;
    let text = format!(
        "{} {}",
        number_text(row, step_down_mm, units),
        unit_suffix(row, units)
    );
    Some(text.trim_end().to_owned())
}

/// The grey placeholder of a tool-derived row while its value is `null`:
/// `tool's: 3 mm`, or `tool's: not set` when the tool has none. `None`
/// for every other row and value.
#[must_use]
pub fn placeholder(
    project: &Project,
    strings: &Strings,
    op: &Operation,
    row: &Row,
) -> Option<String> {
    Slot::of(row).placeholder(project, strings, op)
}

/// `text`, typed into `row`'s field and left (capability 66: "validates on
/// leave"), as a command; `None` when it changes nothing. An empty name is
/// no change, as an empty rename is.
///
/// # Errors
///
/// [`CommandError::NotAQuantity`] when the text is not what the field
/// takes, or empty where the file needs a value;
/// [`CommandError::FieldRefused`] when the file's reader refuses it.
pub fn commit_text(
    project: &Project,
    op: &Operation,
    row: &Row,
    text: &str,
) -> Result<Option<Command>, CommandError> {
    Slot::of(row).commit_text(project, op, text)
}

/// Which of a choice row's options `op` holds.
#[must_use]
pub fn choice(op: &Operation, row: &Row) -> Option<usize> {
    Slot::of(row).choice(op)
}

/// Choosing option `index` of a choice row: its value, built for
/// `project`; `None` when `op` holds it already.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the row is not a choice or has no
/// such option, or the file refuses it.
pub fn choose(
    project: &Project,
    op: &Operation,
    row: &Row,
    index: usize,
) -> Result<Option<Command>, CommandError> {
    Slot::of(row).choose(project, op, index)
}

/// Whether a checkbox row is ticked.
#[must_use]
pub fn checked(op: &Operation, row: &Row) -> bool {
    Slot::of(row).checked(op)
}

/// A checkbox row ticked or not.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the file refuses it.
pub fn set_checked(op: &Operation, row: &Row, on: bool) -> Result<Option<Command>, CommandError> {
    Slot::of(row).set_checked(op, on)
}

/// Whether a switch row's feature is on: its value is not `null`.
#[must_use]
pub fn switched(op: &Operation, row: &Row) -> bool {
    Slot::of(row).switched(op)
}

/// A switch row turned on (its template, built for `project`) or off
/// (`null`); `None` when it is so already. A switched length writes
/// nothing when turned on: its field opens empty, and what is typed is
/// its value (S20).
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the row is not a switch, or the
/// file refuses it.
pub fn switch(
    project: &Project,
    op: &Operation,
    row: &Row,
    on: bool,
) -> Result<Option<Command>, CommandError> {
    Slot::of(row).switch(project, op, on)
}

/// Whether ⟲ is shown: a tool-derived row holding a value of its own.
#[must_use]
pub fn can_reset(op: &Operation, row: &Row) -> bool {
    Slot::of(row).can_reset(op)
}

/// ⟲: a tool-derived row back to `null`, the tool's value; `None` for any
/// other row, or one already `null`.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the file refuses it.
pub fn reset(op: &Operation, row: &Row) -> Result<Option<Command>, CommandError> {
    Slot::of(row).reset(op)
}

/// *Add from library…* in the tool picker at `key` of operation `op`
/// (review feedback, 2026-11-23): the ticked library tools copied into
/// the project, and, when it is one tool the picker would offer, chosen
/// there too, as one command and one undo step. Several tools, or one
/// the operation cannot use (an end mill for a V-Carve), are added as
/// *Add to project* adds them and the operation is left as it is.
/// `None` when nothing is ticked.
#[must_use]
pub fn add_from_library_for(
    project: &Project,
    lib: &dc_library::Library,
    selected: &std::collections::BTreeSet<dc_library::LibraryToolId>,
    op: &dc_project::OperationId,
    key: &str,
) -> Option<Command> {
    let mut tools = crate::library::build_add(lib, &project.tools, selected);
    if tools.is_empty() {
        return None;
    }
    let chosen = || -> Option<Command> {
        let [tool] = tools.as_slice() else {
            return None;
        };
        let operation = project.operations.iter().find(|o| o.id() == op)?;
        // The operation's own tool is held to its kind; a clearing
        // pass's is not.
        if key == "tool" {
            let mut with = project.clone();
            with.tools.push(tool.clone());
            if !offered_tools(&with, operation)
                .iter()
                .any(|offered| offered.id == tool.id)
            {
                return None;
            }
        }
        let next = fields::set(operation, key, Value::from(tool.id.as_str())).ok()?;
        let next = surface::with_a_cleanup_its_tool_cuts(std::slice::from_ref(tool), next);
        Some(Command::AddToolForOperation {
            tool: tool.clone(),
            operation: Box::new(next),
        })
    };
    Some(chosen().unwrap_or_else(|| Command::AddTools(std::mem::take(&mut tools))))
}

/// The tool picker's choice, in `project`: with a Surface Finish's
/// cleanup asking for no pass the tool cannot cut, in the same step
/// ([`surface::with_a_cleanup_its_tool_cuts`]).
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the file refuses it.
pub fn set_tool(
    project: &Project,
    op: &Operation,
    row: &Row,
    tool: &ToolId,
) -> Result<Option<Command>, CommandError> {
    Slot::of(row).set_tool(project, op, tool)
}

/// The tools the Tool row's picker offers for `op`, in project order: for
/// a kind that carves with its bit's flank (V-Carve, Inlay, Photo
/// V-Carve; slice 13, #542), the tools validation takes as that kind's
/// carving bit ([`carving_bit_refused`]); every tool otherwise. So a
/// V-Carve and an Inlay are offered the V-bits and the tapered ball noses
/// (#685), a Photo V-Carve the V-bits alone. A tapered ball nose whose
/// values are still unset is offered, as a tool with no feed is: its
/// fields say what it needs ([`crate::tools::required`]). A file's tool
/// of another type still shows as chosen, marked with validation's
/// message.
#[must_use]
pub fn offered_tools<'p>(project: &'p Project, op: &Operation) -> Vec<&'p Tool> {
    let Some(mut probe) = CarvingProbe::of(project, op) else {
        // A surface operation is offered the cutters it cuts with
        // (phase 7, capabilities 143 and 144); every other kind, all.
        return project
            .tools
            .iter()
            .filter(|tool| surface::cuts_with(op, &tool.cutter))
            .collect();
    };
    project
        .tools
        .iter()
        .filter(|tool| !probe.refuses(tool))
        .collect()
}

/// Whether validation refuses `tool` as the carving bit of `op`
/// (`v_carve_needs_v_bit`: an enabled V-Carve or Inlay carves with a
/// V-bit or a tapered ball nose, a Photo V-Carve with a V-bit). The
/// pickers ask this rather than keep a rule of their own, so they offer
/// exactly what the file accepts. `false` for any other kind, which
/// takes every tool.
#[must_use]
pub fn carving_bit_refused(project: &Project, op: &Operation, tool: &Tool) -> bool {
    CarvingProbe::of(project, op).is_some_and(|mut probe| probe.refuses(tool))
}

/// A project holding one enabled carve and one tool, for asking
/// validation whether that tool may carve it: the carve is `op` with
/// nothing but its kind and its tool kept, and the project has no shapes,
/// pictures or tabs, so the question costs the same however large the
/// project is.
struct CarvingProbe {
    project: Project,
}

impl CarvingProbe {
    /// The probe for `op`; `None` when it is not a carve.
    fn of(project: &Project, op: &Operation) -> Option<Self> {
        let mut carve = op.clone();
        match &mut carve {
            Operation::VCarve(c) => {
                c.enabled = true;
                c.targets.clear();
                c.clearing.clear();
            }
            Operation::Inlay(i) => {
                i.enabled = true;
                i.targets.clear();
                i.boundary.clear();
                i.clearing.clear();
                i.cut_out = None;
            }
            Operation::PhotoVCarve(p) => p.enabled = true,
            // A surface operation is no carve (format 33): validation
            // refuses no tool for one by its cutter.
            Operation::Profile(_)
            | Operation::Pocket(_)
            | Operation::Drill(_)
            | Operation::Bore(_)
            | Operation::Engrave(_)
            | Operation::SurfaceRough(_)
            | Operation::SurfaceFinish(_) => return None,
        }
        Some(Self {
            project: Project {
                version: project.version,
                name: project.name.clone(),
                display_units: project.display_units,
                flatten_tolerance_mm: project.flatten_tolerance_mm,
                arc_fit_tolerance_mm: project.arc_fit_tolerance_mm,
                stock: project.stock.clone(),
                origin: project.origin.clone(),
                heights: project.heights.clone(),
                tools: Vec::new(),
                operations: vec![carve],
                tabs: Vec::new(),
                groups: Vec::new(),
                instances: Vec::new(),
                bitmaps: Vec::new(),
                post_processor: project.post_processor.clone(),
                definitions: std::collections::BTreeMap::new(),
                models: Vec::new(),
                model_tabs: Vec::new(),
            },
        })
    }

    /// Whether validation refuses `tool` as the carve's bit.
    fn refuses(&mut self, tool: &Tool) -> bool {
        for op in &mut self.project.operations {
            match op {
                Operation::VCarve(c) => c.tool.clone_from(&tool.id),
                Operation::Inlay(i) => i.tool.clone_from(&tool.id),
                Operation::PhotoVCarve(p) => p.tool.clone_from(&tool.id),
                Operation::Profile(_)
                | Operation::Pocket(_)
                | Operation::Drill(_)
                | Operation::Bore(_)
                | Operation::Engrave(_)
                | Operation::SurfaceRough(_)
                | Operation::SurfaceFinish(_) => {}
            }
        }
        self.project.tools = vec![tool.clone()];
        dc_project::validate(&self.project)
            .iter()
            .any(|problem| matches!(problem, Problem::VCarveNeedsVBit { .. }))
    }
}

/// A line the editor draws under a row: a hint, or an alert drawn in the
/// error colour with its glyph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// What it says.
    pub text: String,
    /// Whether it is an alert: red, with the error glyph.
    pub alert: bool,
}

impl Note {
    /// A hint.
    fn hint(text: String) -> Self {
        Self { text, alert: false }
    }
}

/// The lines under `slot`'s control for `op` (mock-ups 06 and 07): under a
/// tool picker, the chosen V-bit's cone height or tapered ball nose's
/// cutting height ([`tool_note`]; for an Inlay's own tool, that one bit
/// cuts both boards); under an Inlay's male board thickness, the board
/// left under the band ([`male_base_mm`]), red below
/// [`INLAY_MIN_PLUG_BASE_MM`]; for an Inlay's derived line, the male's
/// planes ([`male_planes`]), the engagement red past the cone or the
/// cutting height, and, cut with a tapered ball nose, its seat line
/// ([`seat_line`]). Empty for any other row.
#[must_use]
pub fn notes(project: &Project, strings: &Strings, op: &Operation, slot: &Slot<'_>) -> Vec<Note> {
    let units = project.display_units;
    match (slot.row.kind, op) {
        (FieldKind::ToolPicker, _) => {
            let Some(cone) = slot
                .tool(project, op)
                .and_then(|tool| tool_note(project, strings, tool))
            else {
                return Vec::new();
            };
            let text = if matches!(op, Operation::Inlay(_)) && slot.key() == "tool" {
                strings.fmt(StrKey::EditorInlayTool, &[("note", &cone)])
            } else {
                cone
            };
            vec![Note::hint(text)]
        }
        (FieldKind::InlayDerived, Operation::Inlay(inlay)) => {
            let Some(planes) = male_planes(project, op) else {
                return vec![Note::hint(
                    strings.get(StrKey::EditorInlayPlanesUnset).to_owned(),
                )];
            };
            let planes_line = strings.fmt(
                StrKey::EditorInlayPlanes,
                &[
                    ("start", &length_text(planes.start_plane_mm, units)),
                    ("floor", &length_text(planes.band_floor_mm, units)),
                ],
            );
            let engagement = length_text(planes.engagement_mm, units);
            let cutter = project
                .tools
                .iter()
                .find(|t| t.id == inlay.tool)
                .map(|t| &t.cutter);
            let engagement_line = match (planes.cone_height_mm, cutter) {
                (Some(cone_mm), Some(ToolKind::VBit { included_angle_deg })) => Note {
                    text: strings.fmt(
                        StrKey::EditorInlayEngagement,
                        &[
                            ("engagement", &engagement),
                            ("angle", &plain(*included_angle_deg)),
                            ("cone", &limit_text(cone_mm, units)),
                        ],
                    ),
                    alert: planes.exceeds_cone(),
                },
                // #685: a tapered ball nose's flank ends at its cutting
                // height, the lower of its flutes and its cap.
                (Some(height_mm), Some(ToolKind::TaperedBallNose { .. })) => Note {
                    text: strings.fmt(
                        StrKey::EditorInlayEngagementTapered,
                        &[
                            ("engagement", &engagement),
                            ("height", &limit_text(height_mm, units)),
                        ],
                    ),
                    alert: planes.exceeds_cone(),
                },
                (None, Some(ToolKind::TaperedBallNose { .. })) => Note::hint(strings.fmt(
                    StrKey::EditorInlayEngagementTaperedUnset,
                    &[("engagement", &engagement)],
                )),
                _ => Note::hint(strings.fmt(
                    StrKey::EditorInlayEngagementNoCone,
                    &[("engagement", &engagement)],
                )),
            };
            let mut lines = vec![Note::hint(planes_line), engagement_line];
            lines.extend(seat_line(project, strings, op).map(Note::hint));
            lines
        }
        // A depth that reaches the stock bottom is a through cut: where
        // it goes to (the maintainer's decision, 2026-11-24).
        (
            FieldKind::Length,
            Operation::Profile(_)
            | Operation::Pocket(_)
            | Operation::Engrave(_)
            | Operation::Bore(_)
            | Operation::Drill(_),
        ) if slot.key() == "depth_mm" => {
            let through = project
                .stock
                .thickness_mm
                .zip(op.depth().and_then(Depth::mm))
                .and_then(|(thickness_mm, depth_mm)| {
                    let cut_mm = op.cut_depth_mm(&project.stock)?;
                    (depth_mm >= thickness_mm - dc_geometry::EPS_MM)
                        .then_some(cut_mm - thickness_mm)
                });
            match through {
                Some(below_mm) if below_mm > dc_geometry::EPS_MM => {
                    vec![Note::hint(strings.fmt(
                        StrKey::EditorThroughCut,
                        &[("below", &length_text(below_mm, units))],
                    ))]
                }
                Some(_) => vec![Note::hint(
                    strings.get(StrKey::EditorThroughCutNoAllowance).to_owned(),
                )],
                None => Vec::new(),
            }
        }
        // A Surface Rough's raster already goes back and forth (both-ways
        // addendum, F3-6): said under its Direction, not only in help.
        (FieldKind::Choice(_), Operation::SurfaceRough(rough))
            if slot.key() == "direction"
                && matches!(
                    rough.clearance,
                    dc_project::ClearanceStrategy::Raster { .. }
                ) =>
        {
            vec![Note::hint(
                strings.get(StrKey::EditorRoughRasterDirection).to_owned(),
            )]
        }
        // The spacing a scallop height comes to, read back.
        (FieldKind::Length, Operation::SurfaceFinish(_)) if slot.key() == "scallop_height_mm" => {
            surface::scallop_note(project, strings, op)
                .map(Note::hint)
                .into_iter()
                .collect()
        }
        (FieldKind::Length, Operation::Inlay(_)) if slot.key() == "male_board.thickness_mm" => {
            male_base_mm(op).map_or_else(Vec::new, |base_mm| {
                vec![Note {
                    text: strings.fmt(
                        StrKey::EditorInlayBase,
                        &[
                            ("base", &length_text(base_mm, units)),
                            ("least", &length_text(INLAY_MIN_PLUG_BASE_MM, units)),
                        ],
                    ),
                    alert: base_mm < INLAY_MIN_PLUG_BASE_MM,
                }]
            })
        }
        _ => Vec::new(),
    }
}

/// What the bench needs to see of an Inlay's male (capability 68a), mm
/// below the male board's top, from `dc-project`'s own rules: its start
/// plane ([`dc_project::InlayOp::male_start_plane_mm`]), its band's flat
/// floor and the bit's flank's engagement there (both
/// [`dc_project::InlayOp::engagement_mm`] on the male board, the depth
/// validation's cone check compares), and the bit's cutting height
/// ([`Tool::cutting_height_mm`]): a V-bit's cone, or the lower of a
/// tapered ball nose's flutes and cap (#685).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MalePlanes {
    /// `depth_mm − glue_gap_mm`: where the male's walls pass exactly
    /// through the design's outline.
    pub start_plane_mm: f64,
    /// `start + plug_depth_mm`: the band's flat floor.
    pub band_floor_mm: f64,
    /// How deep the bit's flank engages: the band floor, since the
    /// board above the start plane is the plug and is never cleared.
    pub engagement_mm: f64,
    /// The Inlay's bit's cutting height: a V-bit's cone height, or a
    /// tapered ball nose's `min(flute length, cap height)`. `None` when
    /// its tool is neither, or lacks a usable value.
    pub cone_height_mm: Option<f64>,
}

impl MalePlanes {
    /// Whether the flank engages deeper than the bit's cutting height, as
    /// validation's `v_bit_cone_exceeded` decides it.
    #[must_use]
    pub fn exceeds_cone(&self) -> bool {
        self.cone_height_mm
            .is_some_and(|cone_mm| self.engagement_mm > cone_mm + dc_geometry::EPS_MM)
    }
}

/// [`MalePlanes`] of Inlay `op`; `None` for another kind, or until its
/// depth, glue gap and plug depth are set.
#[must_use]
pub fn male_planes(project: &Project, op: &Operation) -> Option<MalePlanes> {
    let Operation::Inlay(inlay) = op else {
        return None;
    };
    let start_plane_mm = inlay.male_start_plane_mm()?;
    let engagement_mm = inlay.engagement_mm(Board::Male)?;
    let cone_height_mm = project
        .tools
        .iter()
        .find(|t| t.id == inlay.tool)
        .and_then(Tool::cutting_height_mm);
    Some(MalePlanes {
        start_plane_mm,
        band_floor_mm: engagement_mm,
        engagement_mm,
        cone_height_mm,
    })
}

/// How much of Inlay `op`'s male board is left under its band's floor,
/// mm: its thickness less the male's engagement, as validation's
/// `inlay_plug_base_thin` takes it. `None` for another kind, or until the
/// thickness and the values the floor needs are set.
#[must_use]
pub fn male_base_mm(op: &Operation) -> Option<f64> {
    let Operation::Inlay(inlay) = op else {
        return None;
    };
    Some(inlay.male_board.thickness_mm? - inlay.engagement_mm(Board::Male)?)
}

/// The tools the tool picker of `row` offers for `op`: an Inlay cut-out's
/// the project's flat end mills ([`clearing::tools`]), as a clearing
/// pass's; the operation's own Tool row's, [`offered_tools`].
#[must_use]
pub fn offered_for<'p>(project: &'p Project, op: &Operation, row: &Row) -> Vec<&'p Tool> {
    if row.key == "cut_out.tool" {
        clearing::tools(project)
    } else {
        offered_tools(project, op)
    }
}

/// The groups the editor draws for `op` in `project`, each with its
/// rows: [`fields::groups`], less the rows the operation's tool makes
/// absent ([`surface::absent`]: a Surface Finish's scallop height
/// without a ball, its stepover under a scallop height), and less a
/// group left with none.
#[must_use]
pub fn groups_shown(project: &Project, op: &Operation) -> Vec<(Group, Vec<&'static Row>)> {
    fields::groups(op)
        .into_iter()
        .map(|(group, rows)| {
            let rows: Vec<&'static Row> = rows
                .into_iter()
                .filter(|row| !surface::absent(project, op, row))
                .collect();
            (group, rows)
        })
        .filter(|(_, rows)| !rows.is_empty())
        .collect()
}

/// The ⟲ button's tooltip on `row`: the tool's value, or the stock's size.
#[must_use]
pub const fn reset_label(row: &Row) -> StrKey {
    if row.stock_default.is_some() {
        StrKey::EditorStockReset
    } else {
        StrKey::EditorReset
    }
}

/// The line under a tool picker showing `tool`, in the display units,
/// from [`Tool::cutting_height_mm`], to a shown length's precision and
/// rounded down, since it is a limit ([`units::limit_text`]): a V-bit's
/// cone height, `cone height
/// 3.17 mm` (the V-Carve chapter's `diameter / (2 tan(α/2))`, the depth
/// past which the shank cuts); a tapered ball nose's cutting height,
/// `cutting height 19.05 mm` (#685: the lower of its flutes and where its
/// cone reaches the cutting diameter). `None` for any other cutter, a
/// V-bit whose angle or diameter has no cone, and a tapered ball nose
/// with a value unset or out of range.
#[must_use]
pub fn tool_note(project: &Project, strings: &Strings, tool: &Tool) -> Option<String> {
    let key = match tool.cutter {
        ToolKind::VBit { .. } => StrKey::EditorToolCone,
        ToolKind::TaperedBallNose { .. } => StrKey::EditorToolCuttingHeight,
        ToolKind::EndMill | ToolKind::BallNose | ToolKind::Engraver | ToolKind::Drill => {
            return None;
        }
    };
    let height_mm = tool.cutting_height_mm()?;
    let text = limit_text(height_mm, project.display_units);
    Some(strings.fmt(key, &[("value", &text)]))
}

/// The seat line of Inlay `op` cut with a tapered ball nose (capability
/// 68a; #685): how far its plug's seat moves for an error in the bit's
/// taper and tip radius, from its own `depth_mm` and `plug_depth_mm`
/// ([`dc_project::inlay_seat_sensitivity`]), with the figures of the line
/// `check` prints (`dc_job::summary::seat_lines`), less the operation it
/// names: `seat: moves 0.55 mm per 0.5° of taper, 0.76 mm per 0.05 mm of
/// tip radius; test-fit before gluing`. In millimetres whatever the
/// display units, as its steps are. Shown for a disabled Inlay too, which
/// is still edited. `None` for another kind, an Inlay cut with a V-bit,
/// and until the bit's values, the depth and the plug depth are usable.
#[must_use]
pub fn seat_line(project: &Project, strings: &Strings, op: &Operation) -> Option<String> {
    let Operation::Inlay(inlay) = op else {
        return None;
    };
    let seat = dc_project::inlay_seat_sensitivity(project, inlay)?;
    Some(strings.fmt(
        StrKey::EditorInlaySeat,
        &[
            ("taper", &format!("{:.2}", seat.taper_mm)),
            ("taper_step", &dc_project::SEAT_TAPER_STEP_DEG.to_string()),
            ("tip", &format!("{:.2}", seat.tip_mm)),
            ("tip_step", &dc_project::SEAT_TIP_STEP_MM.to_string()),
        ],
    ))
}

/// `value_mm` in `units` with its suffix, as a shown length
/// ([`units::summary_text`]): `5.5 mm`.
fn length_text(value_mm: f64, units: Units) -> String {
    format!(
        "{} {}",
        units::summary_text(value_mm, units),
        units::suffix(units)
    )
}

/// A limit, `value_mm`, in `units` with its suffix: a shown length
/// rounded down ([`units::limit_text`]), so a depth typed from the note
/// is within it. These notes were drawn at a field's precision, `cone
/// height 5.4993 mm`, so that they could be typed back; rounded down they
/// can be, at the precision every other shown length has.
fn limit_text(value_mm: f64, units: Units) -> String {
    format!(
        "{} {}",
        units::limit_text(value_mm, units),
        units::suffix(units)
    )
}

/// `check`'s carve summary for operation `op` (slice 13, #542): the lines
/// `check` prints for it ([`dc_job::describe_carves`]: its deepest cut,
/// its flat floor, and the ridges where no clearing pass reaches; a line
/// per board for an Inlay), worded from [`crate::warnings::carve_facts`].
/// The editor does not show it (slice 28, #620): the Warnings drawer's
/// note and the status bar do. Empty when `carve_facts` is `None`.
#[must_use]
pub fn carve_summary(app: &App, op: &OperationId) -> Vec<String> {
    crate::warnings::carve_facts(app, op)
        .map(|facts| facts.lines())
        .unwrap_or_default()
}

/// The editor header's inline rename committed (functional spec,
/// capability 66; `experience.md`, section 8, "Inline rename"): `op` with
/// the typed name, trimmed, as one `UpdateOperation` labelled *Rename*;
/// `None` when the name is empty or unchanged, so Enter on an untouched
/// name is no undo step.
///
/// # Errors
///
/// [`CommandError`] when the record refuses the name, which it never
/// does for a string.
pub fn rename(op: &Operation, typed: &str) -> Result<Option<Command>, CommandError> {
    let name = typed.trim();
    if name.is_empty() || name == op.name() {
        return Ok(None);
    }
    fields::set(op, "name", Value::from(name)).map(|next| Some(Command::UpdateOperation(next)))
}

/// The operations `op` can rest on (functional spec, capability 13; for
/// a Surface Rough, rest-rough functional spec, capability 225): a
/// Pocket's, the enabled Pockets before it in the list; a Surface
/// Rough's, the enabled Surface Roughs before it on its side; in list
/// order, by id and name. Never `op` itself or one after it, which
/// validation refuses (`rest_of_invalid`, `surface_rest_of_invalid`);
/// empty for any other kind. One whose targets differ is offered, and
/// validation says so at the row, as a hand-edited file is told.
#[must_use]
pub fn earlier_pockets(project: &Project, op: &Operation) -> Vec<(OperationId, String)> {
    let offered = |other: &Operation| match (op, other) {
        (Operation::Pocket(_), Operation::Pocket(p)) => p.enabled,
        (Operation::SurfaceRough(rest), Operation::SurfaceRough(r)) => {
            r.enabled && r.face == rest.face
        }
        _ => false,
    };
    project
        .operations
        .iter()
        .take_while(|other| other.id() != op.id())
        .filter(|other| offered(other))
        .map(|other| (other.id().clone(), other.name().to_owned()))
        .collect()
}

/// The `rest_of` row's choice: `pocket`'s id, or `null` for none; `None`
/// when `op` holds it already.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the row is not an earlier-Pocket
/// row, or the file refuses it.
pub fn set_earlier_pocket(
    op: &Operation,
    row: &Row,
    pocket: Option<&OperationId>,
) -> Result<Option<Command>, CommandError> {
    if !matches!(row.kind, FieldKind::EarlierPocket) {
        return Err(CommandError::FieldRefused {
            field: row.key.to_owned(),
            reason: "it does not name a Pocket".to_owned(),
        });
    }
    Slot::of(row).update(
        op,
        pocket.map_or(Value::Null, |id| Value::from(id.as_str())),
    )
}

/// The pictures a Photo V-Carve's Picture row offers (capability 67;
/// slice 15, #544): the project's bitmaps, in file order, by id and name.
/// A hidden or a locked one is offered too: neither flag stops an
/// operation cutting.
#[must_use]
pub fn offered_pictures(project: &Project) -> Vec<(BitmapId, String)> {
    project
        .bitmaps
        .iter()
        .map(|bitmap| (bitmap.id.clone(), bitmap.name.clone()))
        .collect()
}

/// The bitmap Photo V-Carve `op` carves; `None` for another kind, and
/// when the project has no bitmap of the id its `image` names (the
/// picture was deleted), which validation reports under the Picture row
/// (`photo_unknown_bitmap`).
#[must_use]
pub fn picture<'p>(project: &'p Project, op: &Operation) -> Option<&'p Bitmap> {
    let Operation::PhotoVCarve(photo) = op else {
        return None;
    };
    project.bitmaps.iter().find(|b| b.id == photo.image)
}

/// What the Picture row shows as chosen for Photo V-Carve `op`: its
/// picture's name, or, when the project no longer has it, the id it still
/// names (`b2 · not in the project`), so the row never reads as empty
/// while the file holds a value. `None` for another kind.
#[must_use]
pub fn picture_text(project: &Project, strings: &Strings, op: &Operation) -> Option<String> {
    let Operation::PhotoVCarve(photo) = op else {
        return None;
    };
    Some(picture(project, op).map_or_else(
        || {
            strings.fmt(
                StrKey::EditorPictureMissing,
                &[("id", photo.image.as_str())],
            )
        },
        |bitmap| bitmap.name.clone(),
    ))
}

/// The Picture row's choice: `op` carving bitmap `picture`; `None` when
/// it carves it already.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the row is not a Picture row
/// ([`Row::picks_picture`]), or the file refuses it.
pub fn set_picture(
    op: &Operation,
    row: &Row,
    picture: &BitmapId,
) -> Result<Option<Command>, CommandError> {
    if !row.picks_picture() {
        return Err(CommandError::FieldRefused {
            field: row.key.to_owned(),
            reason: "it does not name a picture".to_owned(),
        });
    }
    Slot::of(row).update(op, Value::from(picture.as_str()))
}

/// The shapes an Inlay's Boundary row offers (capability 68; phase 3's
/// capability 49f): the project's instances validation takes as a drawn
/// boundary of `op` ([`dc_project::boundary_instance`]: every profile a
/// closed outline, and not one of the Inlay's own targets), in file
/// order, by id and name. The row asks the project's rule rather than keep
/// one of its own, so it offers exactly what the file accepts. A hidden
/// or a locked shape is offered too, as neither flag stops an operation
/// cutting; so is a shape another operation cuts. Whether the design lies
/// inside the shape is not asked here: a boundary that crosses the design
/// is accepted, as a hand-edited file's is, and the row is marked with
/// validation's message. Empty for any other kind.
#[must_use]
pub fn offered_boundaries(project: &Project, op: &Operation) -> Vec<(InstanceId, String)> {
    let Operation::Inlay(inlay) = op else {
        return Vec::new();
    };
    project
        .instances
        .iter()
        // Construction geometry bounds nothing that is cut.
        .filter(|instance| !instance.construction)
        .filter(|instance| dc_project::boundary_instance(project, inlay, &instance.id).is_ok())
        .map(|instance| (instance.id.clone(), instance.name.clone()))
        .collect()
}

/// The shapes Inlay `op`'s male band ends at, as the file lists them;
/// empty for a band grown from the design by the margin, and for any
/// other kind.
#[must_use]
pub fn boundary(op: &Operation) -> &[InstanceId] {
    match op {
        Operation::Inlay(inlay) => &inlay.boundary,
        _ => &[],
    }
}

/// The note beside a Pocket's Stepover row while its field holds `typed`
/// (the smoke test's item 7): the distance between passes that percentage
/// of its tool's diameter comes to, in the project's units
/// ([`crate::tools::step_over_note`]); with the field empty, the tool's
/// own stepover, which the Pocket then takes. `None` for any other row,
/// and for a carve's floor stepover, which is a share of the cut's width
/// on the floor and not of the diameter.
#[must_use]
pub fn step_over_note(
    project: &Project,
    strings: &Strings,
    op: &Operation,
    row: &Row,
    typed: &str,
) -> Option<String> {
    // A Pocket's, a Surface Rough's and a Surface Finish's stepover are
    // shares of the tool's diameter.
    if !matches!(
        op,
        Operation::Pocket(_) | Operation::SurfaceRough(_) | Operation::SurfaceFinish(_)
    ) || row.tool_default != Some(ToolDefault::StepOver)
    {
        return None;
    }
    let tool = project.tools.iter().find(|t| t.id == *op.tool())?;
    let units = project.display_units;
    if typed.trim().is_empty() {
        let fraction = tool.step_over_fraction?;
        return crate::tools::between_passes(strings, fraction * tool.diameter_mm, units);
    }
    crate::tools::step_over_note(strings, tool, typed, units)
}

/// Why a row is not in use, and what its place says (capability 68a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Replaced {
    /// What stands in the field's place (*Set by the boundary*).
    pub note: StrKey,
    /// The whole reason, for the tooltip and the help line.
    pub help: StrKey,
}

/// The rows of an Inlay's record a drawn boundary replaces: the engine
/// reads neither while `boundary` lists a shape (validation's
/// `inlay_margin_ignored`: "the boundary replaces both margin_mm and
/// outline_rounding_mm").
const REPLACED_BY_BOUNDARY: [&str; 2] = ["margin_mm", "outline_rounding_mm"];

/// Why `row` of `op` is not in use, when it is not: an Inlay's Band
/// margin and Outline rounding while its Boundary is a shape, since the
/// boundary then draws the band's edge and the engine ignores both. The
/// editor disables such a row and says why in the field's place; `None`
/// for every row that is in use.
#[must_use]
pub fn replaced(op: &Operation, row: &Row) -> Option<Replaced> {
    let Operation::Inlay(inlay) = op else {
        return None;
    };
    (inlay.has_boundary() && REPLACED_BY_BOUNDARY.contains(&row.key)).then_some(Replaced {
        note: StrKey::EditorBoundaryReplaces,
        help: StrKey::EditorBoundaryReplacesHelp,
    })
}

/// What the rows a boundary replaces held before it was chosen
/// ([`replaced_values`]): each key path of [`replaced`]'s rows with its
/// value, `null` for an unset one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReplacedValues(Vec<(&'static str, Value)>);

/// What the rows a boundary replaces hold in `op` now. The window keeps
/// this for the session as a boundary is chosen, and hands it back to
/// [`choose_boundary`] when *None* is chosen, so the margin the user
/// typed is not lost to a look at a boundary. It is view state: the
/// project never carries it. Empty for another kind.
#[must_use]
pub fn replaced_values(op: &Operation) -> ReplacedValues {
    let Ok(record) = fields::record(op) else {
        return ReplacedValues::default();
    };
    if !matches!(op, Operation::Inlay(_)) {
        return ReplacedValues::default();
    }
    ReplacedValues(
        REPLACED_BY_BOUNDARY
            .iter()
            .map(|key| {
                (
                    *key,
                    fields::get(&record, key).cloned().unwrap_or(Value::Null),
                )
            })
            .collect(),
    )
}

/// The Boundary row's choice as the window makes it: [`set_boundary`],
/// and, when `shapes` is not empty, the margin and the rounding the
/// boundary replaces cleared to `null` in the same command, so the file
/// holds no value the engine ignores and the two rows have nothing to
/// warn about while they are disabled ([`replaced`]). One undo step,
/// named for the boundary; `None` when the record is that already.
///
/// Choosing none puts back what `kept` holds ([`replaced_values`], as
/// the window kept it when the boundary was chosen) in each row that is
/// unset, in the same step; a value the file has since been given
/// stays. With nothing kept the margin is left as it is, which is unset
/// after a boundary: validation then asks for it. `kept` is never
/// written while `shapes` lists a boundary.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] as [`set_boundary`] gives it.
pub fn choose_boundary(
    op: &Operation,
    row: &Row,
    shapes: &[InstanceId],
    kept: Option<&ReplacedValues>,
) -> Result<Option<Command>, CommandError> {
    let mut next = match set_boundary(op, row, shapes)? {
        Some(Command::UpdateOperation(next)) => next,
        Some(other) => return Ok(Some(other)),
        None => op.clone(),
    };
    if !shapes.is_empty() {
        for key in REPLACED_BY_BOUNDARY {
            next = fields::set(&next, key, Value::Null)?;
        }
    } else if let Some(kept) = kept {
        let record = fields::record(&next)?;
        for (key, value) in &kept.0 {
            let unset = fields::get(&record, key).is_none_or(Value::is_null);
            if unset && !value.is_null() && REPLACED_BY_BOUNDARY.contains(key) {
                next = fields::set(&next, key, value.clone())?;
            }
        }
    }
    Ok((next != *op).then_some(Command::UpdateOperation(next)))
}

/// `selected` narrowed to the shapes Inlay `op`'s Boundary row offers
/// ([`offered_boundaries`]), in the selection's order: what the row's
/// *Selected shapes* writes, for a band drawn by several shapes.
#[must_use]
pub fn boundary_of_selection(
    project: &Project,
    op: &Operation,
    selected: &[InstanceId],
) -> Vec<InstanceId> {
    let offered = offered_boundaries(project, op);
    selected
        .iter()
        .filter(|id| offered.iter().any(|(shape, _)| shape == *id))
        .cloned()
        .collect()
}

/// What the Boundary row shows as chosen for Inlay `op`: *None (use the
/// band margin)* for an empty list; one shape's name; several as the
/// Targets row words them (`2 shapes · left, right`). A listed id the
/// project no longer has shows as the id (`i9 · not in the project`), so
/// the row never reads as empty while the file holds a value; validation
/// says so at it (`inlay_boundary_unknown`). `None` for another kind.
#[must_use]
pub fn boundary_text(project: &Project, strings: &Strings, op: &Operation) -> Option<String> {
    let Operation::Inlay(inlay) = op else {
        return None;
    };
    let names: Vec<String> = inlay
        .boundary
        .iter()
        .map(|id| {
            project
                .instances
                .iter()
                .find(|instance| instance.id == *id)
                .map_or_else(
                    || strings.fmt(StrKey::EditorPictureMissing, &[("id", id.as_str())]),
                    |instance| instance.name.clone(),
                )
        })
        .collect();
    let joined = names.join(", ");
    Some(match names.len() {
        0 => strings.get(StrKey::EditorBoundaryNone).to_owned(),
        1 => joined,
        n => strings.fmt(
            StrKey::EditorTargetsMany,
            &[("count", &n.to_string()), ("names", &joined)],
        ),
    })
}

/// The Boundary row's choice: Inlay `op`'s male band ending at `shapes`,
/// each listed once in the order given, or, for none, grown from the
/// design by the margin again. One `UpdateOperation`, so one undo step;
/// `None` when that is what the file lists already. The margin and the
/// rounding are left as they are: with a boundary they do nothing, and
/// validation says so under each until it is cleared
/// (`inlay_margin_ignored`), as a hand-edited file is told.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the row is not a Boundary row
/// ([`Row::picks_boundary`]), or the file refuses it.
pub fn set_boundary(
    op: &Operation,
    row: &Row,
    shapes: &[InstanceId],
) -> Result<Option<Command>, CommandError> {
    if !row.picks_boundary() {
        return Err(CommandError::FieldRefused {
            field: row.key.to_owned(),
            reason: "it does not name a boundary".to_owned(),
        });
    }
    let mut listed: Vec<&InstanceId> = Vec::with_capacity(shapes.len());
    for shape in shapes {
        if !listed.contains(&shape) {
            listed.push(shape);
        }
    }
    Slot::of(row).update(
        op,
        Value::Array(listed.iter().map(|id| Value::from(id.as_str())).collect()),
    )
}

/// A click on the Viewport at `at_mm` (project space, Y-up, mm) while a
/// point row's pick is armed: the row's point there; `None` when it is
/// there already.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] when the row is not a point pick, or
/// the file refuses it.
pub fn pick_point(
    op: &Operation,
    row: &Row,
    at_mm: Point,
) -> Result<Option<Command>, CommandError> {
    if !matches!(row.kind, FieldKind::PointPick) {
        return Err(CommandError::FieldRefused {
            field: row.key.to_owned(),
            reason: "it does not take a point".to_owned(),
        });
    }
    Slot::of(row).update(op, json!({ "x_mm": at_mm.x, "y_mm": at_mm.y }))
}

/// The depth a countersink Drill's V-bit tip reaches below the stock top
/// (S18; slice 12, #541): its start depth plus
/// [`dc_project::countersink_depth_mm`] of its mouth and the V-bit's
/// included angle, the depth `export` states. Shown, never stored: the
/// Drill's `depth_mm` is not used by a countersink. `None` for any other
/// operation or cycle, and when there is nothing to derive it from: the
/// tool is missing or not a V-bit, or the mouth and the angle form no
/// cone.
#[must_use]
pub fn countersink_depth_mm(project: &Project, op: &Operation) -> Option<f64> {
    let Operation::Drill(drill) = op else {
        return None;
    };
    let DrillCycle::Countersink {
        diameter_mm,
        start_depth_mm,
        ..
    } = drill.cycle
    else {
        return None;
    };
    let tool = project.tools.iter().find(|t| t.id == drill.tool)?;
    let ToolKind::VBit { included_angle_deg } = tool.cutter else {
        return None;
    };
    dc_project::countersink_depth_mm(diameter_mm, included_angle_deg).map(|d| start_depth_mm + d)
}

/// What a derived row ([`FieldKind::CountersinkDepth`]) shows for `op`:
/// `derived: 5.5`, the countersink's depth ([`countersink_depth_mm`]) in
/// the display units, or, when there is none, why: the error validation
/// locates on the operation's tool (`countersink_needs_v_bit`, an unknown
/// tool) or its mouth, as `check` words it, else the app's own sentence
/// (a disabled countersink is not validated). `None` for any other row,
/// or an operation that is not a countersink.
#[must_use]
pub fn derived(
    project: &Project,
    strings: &Strings,
    findings: &[Finding],
    op: &Operation,
    row: &Row,
) -> Option<Result<String, String>> {
    if !matches!(row.kind, FieldKind::CountersinkDepth) {
        return None;
    }
    let Operation::Drill(drill) = op else {
        return None;
    };
    let DrillCycle::Countersink { diameter_mm, .. } = drill.cycle else {
        return None;
    };
    if let Some(depth_mm) = countersink_depth_mm(project, op) {
        let value = number_text(row, depth_mm, project.display_units);
        return Some(Ok(
            strings.fmt(StrKey::EditorDerivedValue, &[("value", &value)])
        ));
    }
    let v_bit = project
        .tools
        .iter()
        .any(|t| t.id == drill.tool && matches!(t.cutter, ToolKind::VBit { .. }));
    let mouth = diameter_mm.is_finite() && diameter_mm > 0.0;
    let (key, fallback) = if v_bit && !mouth {
        (
            "cycle.countersink.diameter_mm",
            StrKey::EditorDerivedNeedsMouth,
        )
    } else {
        ("tool", StrKey::EditorDerivedNeedsVBit)
    };
    let field = format!("operations[{}].{key}", op.id());
    let message = findings
        .iter()
        .find(|f| f.tier == Tier::Error && f.field.as_deref() == Some(field.as_str()))
        .map_or_else(|| strings.get(fallback).to_owned(), |f| f.message.clone());
    Some(Err(message))
}

/// The generator's warnings that name an operation but no field, by code,
/// with the row of the operation each is about: a target the kind cannot
/// cut (capability 67; slice 12, #541) is the Targets row's, a corner its
/// relief does not fit (slice 26, #618; mock-up 05's Corners badge) the
/// corner relief's.
const CODE_ROWS: &[(&str, &str)] = &[
    ("drill_target_not_circle", "targets"),
    ("drill_hole_too_small", "targets"),
    ("bore_target_not_circle", "targets"),
    ("bore_no_room", "targets"),
    ("bore_leaves_core", "targets"),
    // An open path under a kind that needs an inside, and a closed one
    // under a Left or Right Profile (capability 67; slice 27, #619).
    ("open_path_skipped", "targets"),
    ("side_needs_open_path", "targets"),
    ("relief_corner_too_tight", "corner_relief"),
    ("relief_corner_not_cut", "corner_relief"),
];

/// The findings located on an operation's rows, matched once
/// ([`fields::row_for`]), for the editor to mark each row with and count
/// on each closed group's header.
#[derive(Debug, Clone, Default)]
pub struct Located<'a> {
    found: Vec<(&'static Row, &'a Finding)>,
}

impl<'a> Located<'a> {
    /// The findings of `findings` located on `op`'s rows: each at a field
    /// under the row that holds it, and each of the generator's warnings
    /// about `op` that name no field under the row its code is about
    /// (by code: `bore_no_room` under Targets,
    /// `relief_corner_too_tight` under the corner relief).
    #[must_use]
    pub fn of(findings: &'a [Finding], op: &Operation) -> Self {
        let rows = fields::rows(op);
        let record = fields::record(op).ok();
        let by_code = |code: &str| {
            let (_, key) = CODE_ROWS.iter().find(|(c, _)| *c == code)?;
            rows.iter().copied().find(|r| r.key == *key)
        };
        let found = findings
            .iter()
            .filter_map(|f| {
                let row = match f.field.as_deref() {
                    Some(field) => fields::row_among(&rows, record.as_ref()?, op, field),
                    None if f.op.as_ref() == Some(op.id()) => f.code.as_deref().and_then(by_code),
                    None => None,
                };
                row.map(|row| (row, f))
            })
            .collect();
        Self { found }
    }

    /// The worst finding at `row`: the first error located on it, else
    /// the first warning, else the first hint.
    #[must_use]
    pub fn status(&self, row: &Row) -> Option<FieldStatus<'a>> {
        self.all(row).into_iter().next()
    }

    /// Every message located on `row`, errors first, then warnings, then
    /// hints, each tier in the findings' order: for a block row (a
    /// clearing list), its items' findings among them
    /// (`clearing_not_descending` at `clearing[1].tool`).
    #[must_use]
    pub fn all(&self, row: &Row) -> Vec<FieldStatus<'a>> {
        [Tier::Error, Tier::Warning, Tier::Hint]
            .into_iter()
            .flat_map(|tier| {
                self.found
                    .iter()
                    .filter(move |(r, f)| r.key == row.key && f.tier == tier)
                    .map(|(_, f)| FieldStatus {
                        tier: f.tier,
                        message: &f.message,
                    })
            })
            .collect()
    }

    /// Everything wrong at `row` ([`Located::all`]) as its field shows it:
    /// the outline and glyph of the worst, the rest in the tooltip.
    #[must_use]
    pub fn problems(&self, strings: &Strings, row: &Row) -> Problems {
        Problems::found(
            strings,
            self.found
                .iter()
                .filter(|(r, _)| r.key == row.key)
                .map(|(_, f)| *f),
        )
    }

    /// What is wrong at the field at `key` of operation `op` itself (a
    /// clearing pass's `clearing[1].tool`): the findings whose field is
    /// exactly that path, for the control drawn there.
    #[must_use]
    pub fn problems_at(&self, strings: &Strings, op: &Operation, key: &str) -> Problems {
        let path = format!("operations[{}].{key}", op.id());
        Problems::found(
            strings,
            self.found
                .iter()
                .filter(|(_, f)| f.field.as_deref() == Some(path.as_str()))
                .map(|(_, f)| *f),
        )
    }

    /// What is wrong at the block `row` and not at one of the fields
    /// drawn inside it (`keys`, each an item's key path): what the
    /// block's own row marks, so a finding is marked once, where it is.
    #[must_use]
    pub fn problems_but(
        &self,
        strings: &Strings,
        op: &Operation,
        row: &Row,
        keys: &[String],
    ) -> Problems {
        let paths: Vec<String> = keys
            .iter()
            .map(|key| format!("operations[{}].{key}", op.id()))
            .collect();
        Problems::found(
            strings,
            self.found
                .iter()
                .filter(|(r, f)| {
                    r.key == row.key && !f.field.as_ref().is_some_and(|field| paths.contains(field))
                })
                .map(|(_, f)| *f),
        )
    }

    /// What a closed group's header shows: the worst tier of the findings
    /// located on its rows, and how many.
    #[must_use]
    pub fn group(&self, group: Group) -> Option<(Tier, usize)> {
        let tiers: Vec<Tier> = self
            .found
            .iter()
            .filter(|(r, _)| r.group == group)
            .map(|(_, f)| f.tier)
            .collect();
        [Tier::Error, Tier::Warning, Tier::Hint]
            .into_iter()
            .find(|tier| tiers.contains(tier))
            .map(|tier| (tier, tiers.len()))
    }
}

/// The worst finding at `row` ([`Located::status`]).
#[must_use]
pub fn status<'a>(
    findings: &'a [Finding],
    _project: &Project,
    op: &Operation,
    row: &Row,
) -> Option<FieldStatus<'a>> {
    Located::of(findings, op).status(row)
}

/// What a closed group's header shows ([`Located::group`]).
#[must_use]
pub fn group_status(
    findings: &[Finding],
    _project: &Project,
    op: &Operation,
    group: Group,
) -> Option<(Tier, usize)> {
    Located::of(findings, op).group(group)
}
