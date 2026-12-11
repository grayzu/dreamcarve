// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Twins in the window (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 190 and 192–194; design addendum, "Twins"): what an
//! operation's row menu offers (*Copy to the other side*, *Link to…*,
//! *Unlink*, *Delete both*), each disabled with its reason; the row's
//! link mark; the editor's strip; a broken or differing link's fixes in
//! place; the *Add twins* note; *on both sides* in the Add menu; and the
//! names the Design Tree's hover lists. Pure functions of the project:
//! the panels draw what they return, and each command is one undo step
//! through `dc_job::twins`.

use dc_job::twins::{changes_on_link, copies_to_the_middle, untwinned_surfaces};
use dc_job::{Finding, Tier};
use dc_project::twin::{first_difference, may_have_twin};
use dc_project::{BitmapId, Face, InstanceId, Operation, OperationId, Project};

use crate::command::Command;
use crate::operations::{Kind, add_on};
use crate::strings::{StrKey, Strings};

/// One item of a menu: its label, its second line, and why it cannot be
/// chosen, when it cannot.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// What it says.
    pub label: String,
    /// Its second line, in muted text, when it has one: what linking
    /// changes.
    pub line: Option<String>,
    /// What hovering it says.
    pub hover: Option<String>,
    /// Why it is disabled; `None` when it can be chosen.
    pub refused: Option<String>,
    /// The command it runs; `None` when it is refused.
    pub command: Option<Command>,
}

/// What an operation's row menu offers for twins; empty in a one-sided
/// project (capabilities 190 and 192).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TwinMenu {
    /// *Copy to the other side* (or *…, to the middle*), for an
    /// operation with no twin.
    pub copy: Option<Item>,
    /// *Link to…*'s submenu, for an operation with no twin, of a kind
    /// that may have one: the other side's operations of its kind.
    pub link: Option<Vec<Item>>,
    /// *Unlink*, for a twin.
    pub unlink: Option<Item>,
    /// *Delete both*, for a twin.
    pub delete_both: Option<Item>,
}

fn find<'p>(project: &'p Project, id: &OperationId) -> Option<&'p Operation> {
    project.operations.iter().find(|o| o.id() == id)
}

/// The side's word, for the window's sentences: *top*, *bottom*.
#[must_use]
pub fn side_word(strings: &Strings, face: Face) -> &str {
    strings.get(match face {
        Face::Top => StrKey::TwinsTop,
        Face::Bottom => StrKey::TwinsBottom,
    })
}

/// An item that runs `command`.
fn item(label: String, command: Command) -> Item {
    Item {
        label,
        line: None,
        hover: None,
        refused: None,
        command: Some(command),
    }
}

/// The twin menu of operation `id` (capabilities 190 and 192).
#[must_use]
pub fn menu(project: &Project, strings: &Strings, id: &OperationId) -> TwinMenu {
    let Some(op) = find(project, id) else {
        return TwinMenu::default();
    };
    if !project.stock.sides.is_two() {
        return TwinMenu::default();
    }
    if op.twin().is_some() {
        return TwinMenu {
            unlink: Some(item(
                strings.get(StrKey::TwinsUnlink).to_owned(),
                Command::Unlink(id.clone()),
            )),
            delete_both: Some(item(
                strings.get(StrKey::TwinsDeleteBoth).to_owned(),
                Command::DeleteBoth(id.clone()),
            )),
            ..TwinMenu::default()
        };
    }
    let copy_label = strings.get(if copies_to_the_middle(op) {
        StrKey::TwinsCopyToTheMiddle
    } else {
        StrKey::TwinsCopy
    });
    let copy_refused = dc_job::twins::copy_to_other_side(project, id, true)
        .err()
        .map(|e| e.to_string());
    let copy = Item {
        label: copy_label.to_owned(),
        line: None,
        hover: copy_refused.clone(),
        command: copy_refused.is_none().then(|| Command::CopyToOtherSide {
            id: id.clone(),
            linked: true,
        }),
        refused: copy_refused,
    };
    let link = may_have_twin(op).is_ok().then(|| {
        project
            .operations
            .iter()
            .filter(|o| o.face() != op.face() && o.kind() == op.kind())
            .map(|other| link_item(project, strings, op, other))
            .collect()
    });
    TwinMenu {
        copy: Some(copy),
        link,
        ..TwinMenu::default()
    }
}

/// *Link to…*'s item for `other`, invoked from `op`: its name and side,
/// what linking changes on it, or why it cannot be linked.
fn link_item(project: &Project, strings: &Strings, op: &Operation, other: &Operation) -> Item {
    let side = side_word(strings, other.face());
    let label = strings.fmt(
        StrKey::TwinsNamedSide,
        &[("name", other.name()), ("side", side)],
    );
    match changes_on_link(project, op.id(), other.id()) {
        Ok(changes) => Item {
            label,
            line: Some(if changes.is_empty() {
                strings.get(StrKey::TwinsLinkNothing).to_owned()
            } else {
                strings.fmt(
                    StrKey::TwinsLinkChanges,
                    &[
                        ("count", &changes.len().to_string()),
                        ("settings", &setting_words(strings, other, &changes)),
                    ],
                )
            }),
            hover: Some(strings.fmt(
                StrKey::TwinsLinkHelp,
                &[("name", other.name()), ("side", side)],
            )),
            refused: None,
            command: Some(Command::LinkTwins {
                from: op.id().clone(),
                to: other.id().clone(),
            }),
        },
        Err(why) => {
            let why = why.to_string();
            Item {
                label,
                line: Some(why.clone()),
                hover: Some(why.clone()),
                refused: Some(why),
                command: None,
            }
        }
    }
}

/// `keys`, settings of `op`, as the editor names them, lower case and
/// joined: *depth, step-over*. A key with no row of its own is named as
/// the file names it.
fn setting_words(strings: &Strings, op: &Operation, keys: &[String]) -> String {
    keys.iter()
        .map(|key| {
            crate::editor::fields::row_for(op, &format!("operations[{}].{key}", op.id()))
                .map_or_else(|| key.clone(), |row| strings.get(row.label).to_lowercase())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A twin's row mark (capability 193).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// The twin.
    pub twin: OperationId,
    /// Its side, which the glyph's click turns the side switch to.
    pub twin_face: Face,
    /// The muted word after the row's name: *bottom*.
    pub side: String,
    /// What hovering the glyph says: *Twin of “Profile 2” on the bottom
    /// side*.
    pub hover: String,
}

/// The link mark of operation `id`'s row; `None` for no twin, or a
/// twin the project does not have.
#[must_use]
pub fn mark(project: &Project, strings: &Strings, id: &OperationId) -> Option<Mark> {
    let op = find(project, id)?;
    let twin = find(project, op.twin()?)?;
    let side = side_word(strings, twin.face()).to_owned();
    Some(Mark {
        twin: twin.id().clone(),
        twin_face: twin.face(),
        hover: strings.fmt(
            StrKey::TwinsHover,
            &[("name", twin.name()), ("side", &side)],
        ),
        side,
    })
}

/// The editor's one-line strip for a twin (capability 193): *Twin of
/// “Profile 2” on the bottom side. Changes here change both, except the
/// name, on/off, list place and tabs.* `None` for no twin.
#[must_use]
pub fn strip(project: &Project, strings: &Strings, id: &OperationId) -> Option<String> {
    let mark = mark(project, strings, id)?;
    let twin = find(project, &mark.twin)?;
    Some(strings.fmt(
        StrKey::TwinsStrip,
        &[("name", twin.name()), ("side", &mark.side)],
    ))
}

/// A broken or differing link's fixes, in place on the operation
/// (capability 194): what is wrong, and **Unlink**, and for twins whose
/// shared settings differ **Take the top's** and **Take the bottom's**.
#[derive(Debug, Clone, PartialEq)]
pub struct Fix {
    /// What validation says of the operation's link.
    pub lines: Vec<String>,
    /// Each button's label and its command, one undo step each.
    pub actions: Vec<(String, Command)>,
}

/// Whether `op` and `twin` are a pair as 199 has it: two-sided, of a kind
/// that may have a twin, each naming the other alone, on opposite sides,
/// of one kind.
fn is_pair(project: &Project, op: &Operation, twin: &Operation) -> bool {
    project.stock.sides.is_two()
        && may_have_twin(op).is_ok()
        && twin.twin() == Some(op.id())
        && op.face() != twin.face()
        && op.kind() == twin.kind()
        && !project.operations.iter().any(|o| {
            o.id() != op.id()
                && o.id() != twin.id()
                && (o.twin() == Some(op.id()) || o.twin() == Some(twin.id()))
        })
}

/// The fixes the editor of `op` offers for its link: `None` when it has
/// no twin Problem. `findings` are the project's (validation's words for
/// what is wrong).
#[must_use]
pub fn fix(
    project: &Project,
    strings: &Strings,
    findings: &[Finding],
    op: &Operation,
) -> Option<Fix> {
    let named = project.operations.iter().any(|o| o.twin() == Some(op.id()));
    if op.twin().is_none() && !named {
        return None;
    }
    let lines: Vec<String> = findings
        .iter()
        .filter(|f| {
            f.tier == Tier::Error
                && f.op.as_ref() == Some(op.id())
                && f.field
                    .as_deref()
                    .is_some_and(|field| field.ends_with(".twin"))
        })
        .map(|f| f.message.clone())
        .collect();
    let twin = op.twin().and_then(|id| find(project, id));
    let mut actions = vec![(
        strings.get(StrKey::TwinsUnlink).to_owned(),
        Command::Unlink(op.id().clone()),
    )];
    match twin {
        Some(twin) if is_pair(project, op, twin) => {
            let (top, bottom) = if op.face() == Face::Top {
                (op, twin)
            } else {
                (twin, op)
            };
            // Linked as they should be, and equal: nothing to fix.
            first_difference(project, top, bottom)?;
            actions.push((
                strings.get(StrKey::TwinsTakeTop).to_owned(),
                Command::TakeTwinSettings(top.id().clone()),
            ));
            actions.push((
                strings.get(StrKey::TwinsTakeBottom).to_owned(),
                Command::TakeTwinSettings(bottom.id().clone()),
            ));
        }
        _ => {}
    }
    Some(Fix { lines, actions })
}

/// The note above the Operations list of a two-sided project whose
/// top-side surface operations have no twin (capability 190): *2
/// surface operations have no twin on the bottom side*, with **Add
/// twins**. `None` when there are none.
#[must_use]
pub fn add_twins_note(project: &Project, strings: &Strings) -> Option<String> {
    if !project.stock.sides.is_two() {
        return None;
    }
    let count = untwinned_surfaces(project).len();
    (count > 0).then(|| strings.fmt(StrKey::TwinsAddNote, &[("count", &count.to_string())]))
}

/// The kinds the Add menu also offers *on both sides* in a two-sided
/// project (capability 190): Surface Rough and Surface Finish, when the
/// menu offers them.
#[must_use]
pub fn both_sides_kinds(project: &Project, available: &[Kind]) -> Vec<Kind> {
    if !project.stock.sides.is_two() {
        return Vec::new();
    }
    available
        .iter()
        .copied()
        .filter(|k| matches!(k, Kind::SurfaceRough | Kind::SurfaceFinish))
        .collect()
}

/// *`kind` on both sides*: the operation on side `face` and its twin on
/// the other, one undo step; `None` where [`both_sides_kinds`] does not
/// offer it.
#[must_use]
pub fn add_on_both_sides(
    project: &Project,
    strings: &Strings,
    kind: Kind,
    selected: &[InstanceId],
    face: Face,
) -> Option<Command> {
    let offered = crate::operations::add_menu(project, strings, selected, &[] as &[BitmapId]);
    if !both_sides_kinds(project, &offered.available).contains(&kind) {
        return None;
    }
    match add_on(project, strings, kind, selected, &[], face)? {
        Command::AddOperation(operation) => Some(Command::AddOnBothSides(Box::new(operation))),
        _ => None,
    }
}

/// An operation as the Design Tree's hover lists it: its name, and in a
/// two-sided project its side, *Surface Rough 1 (top)* (capability 193).
#[must_use]
pub fn listed_name(project: &Project, strings: &Strings, op: &Operation) -> String {
    if project.stock.sides.is_two() {
        strings.fmt(
            StrKey::TwinsNamedSide,
            &[("name", op.name()), ("side", side_word(strings, op.face()))],
        )
    } else {
        op.name().to_owned()
    }
}
