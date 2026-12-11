// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The depth field (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 196–198; design addendum, "The depth field"): one plain
//! length field that shows the resolved depth with its choice in front
//! of it in muted text, a ⋯ menu of the choices, the words the keyboard
//! takes for them, and the Stock step's list of operations a thickness
//! change left short of the far face. Pure functions: the panel draws
//! what they return.

use dc_geometry::EPS_MM;
use dc_project::{Depth, Operation, OperationId, Project, SHORT_OF_THROUGH_MM, Units};
use serde_json::Value;

use crate::command::Command;
use crate::error::CommandError;
use crate::strings::{StrKey, Strings};
use crate::units;

/// The key of the depth row.
pub const KEY: &str = "depth_mm";

/// A depth choice, as the ⋯ menu offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// A number, as typed.
    Depth,
    /// Through.
    Through,
    /// Leave at the bottom.
    Leave,
    /// To the middle, two-sided only.
    Middle,
}

/// One item of the ⋯ menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The choice.
    pub choice: Choice,
    /// Its name.
    pub label: String,
    /// Its one-line meaning.
    pub line: String,
    /// Whether it is the one chosen.
    pub ticked: bool,
}

/// What the field shows beside the number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The muted words in front of the number: `Through ·`, `Leave 0.50
    /// mm ·`, `To the middle ·`; `None` for a plain number.
    pub prefix: Option<String>,
    /// The note under the field while the choice cannot be resolved for
    /// want of the stock's thickness (capability 197).
    pub needs_thickness: Option<String>,
}

/// The depth `op` has as set, for the five kinds that take a choice;
/// `None` for every other kind, and for a countersink Drill, whose
/// depth follows its tool.
fn set_depth(op: &Operation) -> Option<Option<Depth>> {
    match op {
        Operation::Profile(o) => Some(o.depth),
        Operation::Pocket(o) => Some(o.depth),
        Operation::Drill(o) if !o.cycle.is_countersink() => Some(o.depth),
        Operation::Bore(o) => Some(o.depth),
        Operation::Engrave(o) => Some(o.depth),
        _ => None,
    }
}

/// Whether `op` may be To the middle in `project`: two-sided, and a
/// kind that may have a twin (capability 195).
fn middle_offered(project: &Project, op: &Operation) -> bool {
    project.stock.sides.is_two() && !matches!(op, Operation::Engrave(_))
}

/// A length in `units` with its suffix, as the depth's words show it:
/// `0.50 mm`, `0.020 in`.
fn length(value_mm: f64, project_units: Units) -> String {
    let decimals = match project_units {
        Units::Mm => 2,
        Units::Inch => 3,
    };
    units::format(value_mm, project_units, decimals)
}

/// The one-click choices the empty depth field of `op` offers beside
/// its prompt (capability 195): in a two-sided project **To the
/// middle** first, then **Through**; one-sided, Through alone. Empty
/// when a depth is set, and for a kind with no choice: a depth is never
/// defaulted, only offered.
#[must_use]
pub fn offers(project: &Project, op: &Operation) -> Vec<Choice> {
    if set_depth(op) != Some(None) {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(2);
    if middle_offered(project, op) {
        out.push(Choice::Middle);
    }
    out.push(Choice::Through);
    out
}

/// What the depth field of `op` shows beside its number; `None` for an
/// operation with no depth choice.
#[must_use]
pub fn shown(project: &Project, strings: &Strings, op: &Operation) -> Option<Shown> {
    let depth = set_depth(op)??;
    let prefix = match depth {
        Depth::Mm(_) => None,
        Depth::Through => Some(strings.get(StrKey::EditorDepthShownThrough).to_owned()),
        Depth::Middle => Some(strings.get(StrKey::EditorDepthShownMiddle).to_owned()),
        Depth::Leave { leave_mm } => Some(strings.fmt(
            StrKey::EditorDepthShownLeave,
            &[("leave", &length(leave_mm, project.display_units))],
        )),
    };
    let needs_thickness = (depth.follows_stock() && project.stock.thickness_mm.is_none())
        .then(|| strings.get(StrKey::EditorDepthNeedsThickness).to_owned());
    Some(Shown {
        prefix,
        needs_thickness,
    })
}

/// The number the depth field of `op` shows, mm: the resolved depth of
/// a choice (S32), the number of a plain depth; `None` while unset or
/// unresolved.
#[must_use]
pub fn shown_mm(project: &Project, op: &Operation) -> Option<f64> {
    match set_depth(op)?? {
        Depth::Mm(depth_mm) => Some(depth_mm),
        depth => project
            .stock
            .resolve_depth_mm(Some(depth), op.through_cut_allowance_mm())
            .ok(),
    }
}

/// The ⋯ menu of the depth of `op` (capability 196): *Depth*, *Through*,
/// *Leave at the bottom*, and in a two-sided project *To the middle*,
/// the chosen one ticked. Empty for an operation with no depth choice.
#[must_use]
pub fn menu(project: &Project, strings: &Strings, op: &Operation) -> Vec<Item> {
    let Some(depth) = set_depth(op) else {
        return Vec::new();
    };
    let chosen = match depth {
        None | Some(Depth::Mm(_)) => Choice::Depth,
        Some(Depth::Through) => Choice::Through,
        Some(Depth::Leave { .. }) => Choice::Leave,
        Some(Depth::Middle) => Choice::Middle,
    };
    let mut items = vec![
        (
            Choice::Depth,
            StrKey::EditorDepthDepth,
            strings.get(StrKey::EditorDepthDepthLine).to_owned(),
        ),
        (
            Choice::Through,
            StrKey::EditorDepthThrough,
            strings.get(StrKey::EditorDepthThroughLine).to_owned(),
        ),
        (
            Choice::Leave,
            StrKey::EditorDepthLeave,
            strings.get(StrKey::EditorDepthLeaveLine).to_owned(),
        ),
    ];
    if middle_offered(project, op) {
        items.push((
            Choice::Middle,
            StrKey::EditorDepthMiddle,
            strings.fmt(
                StrKey::EditorDepthMiddleLine,
                &[(
                    "allowance",
                    &length(op.through_cut_allowance_mm(), project.display_units),
                )],
            ),
        ));
    }
    items
        .into_iter()
        .map(|(choice, label, line)| Item {
            choice,
            label: strings.get(label).to_owned(),
            line,
            ticked: choice == chosen,
        })
        .collect()
}

/// The skin *Leave at the bottom* starts with: 0.5 mm, or 1/32 in in an
/// inch project (the design addendum's open question 2).
#[must_use]
pub const fn first_leave_mm(project_units: Units) -> f64 {
    match project_units {
        Units::Mm => 0.5,
        Units::Inch => 0.793_75,
    }
}

/// `op` with its depth set to `depth`.
///
/// # Errors
///
/// [`CommandError::FieldRefused`] for an operation with no depth choice.
pub fn with_depth(op: &Operation, depth: Option<Depth>) -> Result<Operation, CommandError> {
    let value = serde_json::to_value(depth).map_err(|e| CommandError::FieldRefused {
        field: KEY.to_owned(),
        reason: e.to_string(),
    })?;
    if set_depth(op).is_none() {
        return Err(CommandError::FieldRefused {
            field: KEY.to_owned(),
            reason: "this operation's depth takes no choice".to_owned(),
        });
    }
    super::set::set(op, KEY, value)
}

/// The command that sets `op`'s depth to `choice` from its ⋯ menu;
/// `None` when it is so already. *Depth* keeps the resolved number, so
/// the field shows what it showed; *Leave at the bottom* starts with
/// [`first_leave_mm`].
///
/// # Errors
///
/// [`CommandError::FieldRefused`] for an operation with no depth choice,
/// and for To the middle where it is not offered.
pub fn choose(
    project: &Project,
    op: &Operation,
    choice: Choice,
) -> Result<Option<Command>, CommandError> {
    let current = set_depth(op).ok_or_else(|| CommandError::FieldRefused {
        field: KEY.to_owned(),
        reason: "this operation's depth takes no choice".to_owned(),
    })?;
    let next = match choice {
        Choice::Depth => match current {
            None | Some(Depth::Mm(_)) => return Ok(None),
            Some(_) => shown_mm(project, op).map(Depth::Mm),
        },
        Choice::Through => Some(Depth::Through),
        Choice::Leave => match current {
            Some(Depth::Leave { .. }) => return Ok(None),
            _ => Some(Depth::Leave {
                leave_mm: first_leave_mm(project.display_units),
            }),
        },
        Choice::Middle => {
            if !middle_offered(project, op) {
                return Err(CommandError::FieldRefused {
                    field: KEY.to_owned(),
                    reason: MIDDLE_NEEDS_TWO.to_owned(),
                });
            }
            Some(Depth::Middle)
        }
    };
    if next == current {
        return Ok(None);
    }
    Ok(Some(Command::UpdateOperation(with_depth(op, next)?)))
}

/// Why To the middle is refused in a one-sided project.
const MIDDLE_NEEDS_TWO: &str = "To the middle needs two sides";

/// `text` typed into the depth field of `op`, when it is one of the
/// field's words (capability 196): `through` or `stock`, Through;
/// `stock - n` or `stock − n` with any length, Leave of that much;
/// `middle` or `mid`, To the middle, in a two-sided project. `None` when
/// it is not a word, for the field's sums to read.
///
/// # Errors
///
/// [`CommandError::NotAQuantity`] for `stock +` anything, `middle` with
/// arithmetic, a word for a choice the operation does not take, and a
/// Leave whose length cannot be read.
pub fn typed(project: &Project, op: &Operation, text: &str) -> Result<Option<Depth>, CommandError> {
    let refused = |reason: &str| CommandError::NotAQuantity {
        text: text.to_owned(),
        reason: reason.to_owned(),
    };
    let word = text.trim().to_lowercase();
    let starts = |w: &str| {
        word.strip_prefix(w)
            .map(str::trim_start)
            .filter(|rest| rest.is_empty() || !rest.starts_with(char::is_alphanumeric))
    };
    let depth = if word == "through" || word == "stock" {
        Depth::Through
    } else if word == "middle" || word == "mid" {
        if !middle_offered(project, op) {
            return Err(refused(MIDDLE_NEEDS_TWO));
        }
        Depth::Middle
    } else if let Some(rest) = starts("middle").or_else(|| starts("mid")) {
        if rest.starts_with(['+', '-', '−']) {
            return Err(refused(
                "how far past the middle is the through-cut allowance's to say",
            ));
        }
        return Ok(None);
    } else if let Some(rest) = starts("stock") {
        if rest.starts_with('+') {
            return Err(refused(
                "deeper than the stock is the through-cut allowance's to say",
            ));
        }
        let Some(skin) = rest
            .strip_prefix('-')
            .or_else(|| rest.strip_prefix('−'))
            .map(str::trim)
        else {
            return Ok(None);
        };
        let leave_mm = units::parse_length_mm(skin, project.display_units)?;
        if leave_mm < 0.0 {
            return Err(refused("leave 0 or more at the bottom"));
        }
        Depth::Leave { leave_mm }
    } else {
        return Ok(None);
    };
    if set_depth(op).is_none() {
        return Err(refused("this operation's depth takes no choice"));
    }
    Ok(Some(depth))
}

/// [`typed`] as the file's value, for the editor's parse.
///
/// # Errors
///
/// As [`typed`].
pub(crate) fn typed_value(
    project: &Project,
    op: &Operation,
    text: &str,
) -> Result<Option<Value>, CommandError> {
    Ok(typed(project, op, text)?.and_then(|depth| serde_json::to_value(depth).ok()))
}

/// One operation the Stock step lists after a change of the thickness
/// (capability 198): its plain depth went through at the old thickness
/// and does not at the new one.
#[derive(Debug, Clone, PartialEq)]
pub struct WentShort {
    /// The operation.
    pub op: OperationId,
    /// Its name.
    pub name: String,
    /// Its depth, mm.
    pub depth_mm: f64,
    /// What it now leaves above the far face, mm.
    pub leaves_mm: f64,
}

/// The operations whose plain depth was a through cut in `before`'s
/// stock and is not in `after`'s, in list order; none when the
/// thickness did not change, or either is unset.
#[must_use]
pub fn went_short(before: &Project, after: &Project) -> Vec<WentShort> {
    let (Some(old_mm), Some(new_mm)) = (before.stock.thickness_mm, after.stock.thickness_mm) else {
        return Vec::new();
    };
    if (old_mm - new_mm).abs() <= EPS_MM {
        return Vec::new();
    }
    after
        .operations
        .iter()
        .filter_map(|op| {
            let Some(Some(Depth::Mm(depth_mm))) = set_depth(op) else {
                return None;
            };
            let was_through = depth_mm >= old_mm - EPS_MM;
            let is_through = depth_mm >= new_mm - EPS_MM;
            (was_through && !is_through).then(|| WentShort {
                op: op.id().clone(),
                name: op.name().to_owned(),
                depth_mm,
                leaves_mm: new_mm - depth_mm,
            })
        })
        .collect()
}

/// The words the Stock step says of `short` (capability 198):
/// *`Profile 1` went through at 12 mm and now leaves 0.70 mm*.
#[must_use]
pub fn went_short_text(strings: &Strings, project_units: Units, short: &WentShort) -> String {
    strings.fmt(
        StrKey::EditorDepthWentShort,
        &[
            ("name", &short.name),
            ("depth", &length(short.depth_mm, project_units)),
            ("leaves", &length(short.leaves_mm, project_units)),
        ],
    )
}

/// *Make it Through* for each of `ops` in `project`, one undo step
/// (capability 198, and the `depth_past_stock` and
/// `depth_short_of_through` fixes).
///
/// # Errors
///
/// [`CommandError::NothingToDo`] for no operation; an unknown id or an
/// operation with no depth choice.
pub fn make_through(project: &Project, ops: &[OperationId]) -> Result<Command, CommandError> {
    set_depths(
        project,
        &ops.iter()
            .map(|id| (id.clone(), Depth::Through))
            .collect::<Vec<_>>(),
    )
}

/// The command that sets each operation's depth, one undo step.
///
/// # Errors
///
/// As [`make_through`].
pub fn set_depths(
    project: &Project,
    depths: &[(OperationId, Depth)],
) -> Result<Command, CommandError> {
    if depths.is_empty() {
        return Err(CommandError::NothingToDo);
    }
    let mut changed = Vec::with_capacity(depths.len());
    for (id, depth) in depths {
        let op = project
            .operations
            .iter()
            .find(|op| op.id() == id)
            .ok_or_else(|| CommandError::UnknownOperation { id: id.clone() })?;
        changed.push(with_depth(op, Some(*depth))?);
    }
    Ok(Command::SetDepths(changed))
}

/// What the depth field offers to fix in place, and the commands of its
/// buttons (capability 198): a plain depth past the stock and its
/// allowance, *Make it Through*.
#[derive(Debug, Clone, PartialEq)]
pub struct Fix {
    /// What is wrong, in a sentence.
    pub text: String,
    /// Each button's label and its command, one undo step each.
    pub actions: Vec<(String, Command)>,
}

/// The fix the depth field of `op` offers in `project`, if any.
#[must_use]
pub fn fix(project: &Project, strings: &Strings, op: &Operation) -> Option<Fix> {
    let Some(Depth::Mm(depth_mm)) = set_depth(op)? else {
        return None;
    };
    let thickness_mm = project.stock.thickness_mm?;
    let allowance_mm = op.through_cut_allowance_mm();
    let units = project.display_units;
    let through = || {
        make_through(project, std::slice::from_ref(op.id()))
            .ok()
            .map(|command| {
                (
                    strings.get(StrKey::EditorDepthMakeThrough).to_owned(),
                    command,
                )
            })
    };
    if depth_mm > thickness_mm + allowance_mm + EPS_MM {
        return Some(Fix {
            text: strings.fmt(
                StrKey::EditorDepthPastStock,
                &[
                    ("depth", &length(depth_mm, units)),
                    ("thickness", &length(thickness_mm, units)),
                ],
            ),
            actions: through().into_iter().collect(),
        });
    }
    // Leaves less than 1 mm: a through cut that no longer reaches, or a
    // skin a Leave would keep (`depth_short_of_through`).
    if depth_mm > thickness_mm - SHORT_OF_THROUGH_MM && depth_mm < thickness_mm - EPS_MM {
        let leaves_mm = thickness_mm - depth_mm;
        let leave = set_depths(
            project,
            &[(
                op.id().clone(),
                Depth::Leave {
                    leave_mm: leaves_mm,
                },
            )],
        )
        .ok()
        .map(|command| {
            (
                strings.get(StrKey::EditorDepthLeaveThisMuch).to_owned(),
                command,
            )
        });
        return Some(Fix {
            text: strings.fmt(
                StrKey::EditorDepthShortOfThrough,
                &[
                    ("depth", &length(depth_mm, units)),
                    ("leaves", &length(leaves_mm, units)),
                    ("thickness", &length(thickness_mm, units)),
                ],
            ),
            actions: through().into_iter().chain(leave).collect(),
        });
    }
    None
}
