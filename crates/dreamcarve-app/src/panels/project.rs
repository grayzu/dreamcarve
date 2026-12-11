// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The project's settings (`docs/specs/phase-4/functional.md`,
//! capabilities 53, 60, 61 and 62; mock-up `03-stock-origin.svg`;
//! `redesign.md`, "The steps"), in the two steps that own them. The
//! **Stock** step ([`stock_step`], which Project ▸ Project Settings…
//! opens) is Units first, a `mm` / `in` segmented control (#615), then
//! the stock's width, height and thickness with *Fit to shapes*, and the
//! Origin section. The **Export** step's output settings ([`output`]) are
//! the Post-processor, Heights and Tolerances sections, each closed until
//! it is wanted, with one line of its values on its header
//! (`dc_app::project::Group::summary`).
//! Every row edits the project in place and applies when it is left, one
//! undo step, with no OK or Cancel (`experience.md`, section 1); every
//! field is marked with what validation says of it, and draws no line
//! for it (section 7, "Field problem"). What each row
//! writes, its text and its message come from `dc_app::project`; this
//! module only draws them and hands the commands to the window.
//!
//! The park point is typed, or picked: *Click on the view* arms the
//! Viewport, whose next click sets it ([`park_pick_armed`]). The armed
//! state is the window's view state, kept in egui's memory so the
//! Viewport reads it without the panel holding project data.

use dc_app::problems::Problems;
use dc_app::project::{self, Choice, Field, FieldStatus, Group, Offer, OriginPreset};
use dc_app::{Command, StrKey, Strings};
use dc_job::{Finding, Tier};
use dc_project::{
    FirstToolMode, OriginZ, Project, SpindleControl, ToolChangeMode, ToolNumbering, Units,
};
use eframe::egui::{self, Id, Ui};

use crate::shell::theme;
use crate::shell::window::{Action, FrameState};
use crate::widgets::button::{ButtonSpec, Kind, button};
use crate::widgets::checkbox::checkbox;
use crate::widgets::icon::Icon;
use crate::widgets::problem::{self, Place};
use crate::widgets::row::{self, GAP_PX};
use crate::widgets::section::{Header, section_with};
use crate::widgets::segmented::segmented;
use crate::widgets::toggle::toggle;
use crate::widgets::unit_field::{UnitField, field as unit_field};

/// The panel's content margin, px (`experience.md`, section 3).
const MARGIN_PX: i8 = 16;

/// The Stock step's Origin section, by its `gui.toml` name.
const ORIGIN: &str = "project.origin";

/// The sections, by their `gui.toml` name, and whether each starts open.
/// The Export step's three start closed, their values on their headers,
/// so the whole export shows without scrolling.
const SECTIONS: [(&str, bool); 4] = [
    (ORIGIN, true),
    ("project.post", false),
    ("project.heights", false),
    ("project.tolerances", false),
];

/// An output group's `gui.toml` name.
const fn section_name(group: Group) -> &'static str {
    match group {
        Group::Post => "project.post",
        Group::Heights => "project.heights",
        Group::Tolerances => "project.tolerances",
    }
}

/// The `gui.toml` name of the section that holds the field at `path`, as
/// validation names it: one of the Export step's groups, or the Stock
/// step's Origin. A Warnings row about a setting opens it, besides the
/// step. `None` for a field in no section that closes.
pub(crate) fn group_section(path: &str) -> Option<&'static str> {
    let origin = path
        .strip_prefix("origin")
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    Group::of_field(path)
        .map(section_name)
        .or(origin.then_some(ORIGIN))
}

/// Where the field a Warnings row asked for waits to be focused.
fn focus_id() -> Id {
    Id::unique("dc.project.focus")
}

/// Asks the Stock or the Export step to focus and scroll to the row of
/// the field at `path` (a finding's `field`) when it next draws it
/// (capability 76). A typed field takes the keyboard focus; a chosen row
/// is scrolled to.
pub(crate) fn request_focus(ctx: &egui::Context, path: &str) {
    ctx.data_mut(|d| d.insert_temp(focus_id(), path.to_owned()));
}

/// Whether a Warnings row asked for the row `locates` matches; asked
/// once, so dropped when it is.
fn take_focus(ui: &Ui, locates: impl Fn(&str) -> bool) -> bool {
    let asked = ui
        .data(|d| d.get_temp::<String>(focus_id()))
        .is_some_and(|path| locates(&path));
    if asked {
        ui.data_mut(|d| d.remove::<String>(focus_id()));
    }
    asked
}

/// Drops a focus asked of a row of step `step` that it did not draw (a
/// custom origin's X on a preset origin), so it cannot land later.
fn forget_focus(ui: &Ui, step: dc_app::steps::Step) {
    let stale = ui
        .data(|d| d.get_temp::<String>(focus_id()))
        .is_some_and(|path| dc_app::steps::step_of_field(&path) == step);
    if stale {
        ui.data_mut(|d| d.remove::<String>(focus_id()));
    }
}

/// Where the Viewport's park pick is armed.
fn park_pick_id() -> Id {
    Id::unique("dc.project.park_pick")
}

/// Whether the next click on the Viewport sets the park point.
pub(crate) fn park_pick_armed(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(park_pick_id()))
        .unwrap_or(false)
}

/// Arms or disarms the Viewport's park pick.
pub(crate) fn arm_park_pick(ctx: &egui::Context, armed: bool) {
    ctx.data_mut(|d| d.insert_temp(park_pick_id(), armed));
}

/// What every row reads.
struct Cx<'a> {
    strings: &'a Strings,
    project: &'a Project,
    findings: &'a [Finding],
    sections: &'a std::collections::BTreeMap<String, bool>,
    /// The operations a change of the thickness left short of the far
    /// face (twins-and-through capability 198).
    went_short: Vec<dc_app::editor::depth::WentShort>,
}

impl Cx<'_> {
    fn open(&self, name: &str) -> bool {
        let default = SECTIONS
            .iter()
            .find(|(n, _)| *n == name)
            .is_some_and(|(_, open)| *open);
        self.sections.get(name).copied().unwrap_or(default)
    }
}

/// What the rows of `state`'s project read.
fn cx<'a>(state: &'a FrameState<'_>) -> Cx<'a> {
    Cx {
        strings: state.app.strings(),
        project: state.app.project(),
        findings: state.app.warnings(),
        sections: &state.prefs.sections,
        went_short: state.app.went_short(),
    }
}

/// The Stock step's content, under its title: Units, the stock's size
/// with *Fit to shapes*, and the Origin section, in a scroll area that
/// fills the card.
pub(crate) fn stock_step(ui: &mut Ui, state: &FrameState<'_>, out: &mut Vec<Action>) {
    let cx = cx(state);
    crate::widgets::scroll::show(
        ui,
        egui::ScrollArea::vertical()
            .id_salt("stock_step")
            .auto_shrink(false),
        crate::widgets::scroll::Surface::Panel,
        |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    left: MARGIN_PX,
                    right: MARGIN_PX,
                    top: 0,
                    bottom: MARGIN_PX,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(GAP_PX, 4.0);
                    units_row(ui, &cx, out);
                    stock(ui, &cx, out);
                    origin(ui, &cx, out);
                });
        },
    );
    forget_focus(ui, dc_app::steps::Step::Stock);
}

/// The Export step's output settings: the Post-processor, Heights and
/// Tolerances sections, laid out where the step puts them.
pub(crate) fn output(ui: &mut Ui, state: &FrameState<'_>, out: &mut Vec<Action>) {
    let cx = cx(state);
    ui.spacing_mut().item_spacing = egui::vec2(GAP_PX, 4.0);
    post(ui, state, &cx, out);
    heights(ui, &cx, out);
    tolerances(ui, &cx, out);
    forget_focus(ui, dc_app::steps::Step::Export);
}

/// **Units**, the first row (capability 53): a `mm` / `in` segmented
/// control setting the project's display units, one undo step that
/// changes no stored length.
fn units_row(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    const OPTIONS: [Units; 2] = [Units::Mm, Units::Inch];
    ui.horizontal(|ui| {
        row::label(
            ui,
            cx.strings.get(StrKey::ProjectUnits),
            cx.strings.get(StrKey::ProjectUnitsHelp),
            Some("display_units"),
        );
        let labels = [
            cx.strings.get(StrKey::ProjectUnitsMm),
            cx.strings.get(StrKey::ProjectUnitsIn),
        ];
        let selected = OPTIONS
            .iter()
            .position(|u| *u == cx.project.display_units)
            .unwrap_or(0);
        let width = ui.available_width();
        let shown =
            ui.scope(|ui| segmented(ui, Id::unique("project.units"), &labels, selected, width));
        let _ =
            crate::widgets::help::control(ui, shown.response, cx.strings.get(StrKey::ProjectUnits));
        if let Some(units) = shown.inner.and_then(|n| OPTIONS.get(n)) {
            out.push(Action::run(Command::SetDisplayUnits(*units)));
        }
    });
}

/// A section with its header's located count and, for an output group,
/// its values while it is closed; the action that flips it when its
/// header was clicked.
fn group(
    ui: &mut Ui,
    cx: &Cx<'_>,
    (name, summarised): (&str, Option<Group>),
    title: StrKey,
    rows: (&[Field], &[Choice]),
    body: impl FnOnce(&mut Ui),
) -> Option<Action> {
    let open = cx.open(name);
    let summary = summarised
        .filter(|_| !open)
        .map(|group| group.summary(cx.strings, cx.project))
        .unwrap_or_default();
    let statuses: Vec<FieldStatus<'_>> = rows
        .0
        .iter()
        .filter_map(|f| f.status(cx.findings))
        .chain(rows.1.iter().filter_map(|c| c.status(cx.findings)))
        .collect();
    let worst = [Tier::Error, Tier::Warning, Tier::Hint]
        .into_iter()
        .find(|tier| statuses.iter().any(|s| s.tier == *tier));
    let located = worst.map(|tier| (tier, statuses.len()));
    section_with(
        ui,
        Id::unique(name),
        cx.strings.get(title),
        Header {
            open,
            located,
            summary: &summary,
            collapses: true,
        },
        body,
    )
    .then(|| Action::SetSection {
        name: name.to_owned(),
        open: !open,
    })
}

/// A typed field's row: the label and the field, marked with what is
/// wrong at it (the reason it refused the text, the findings located on
/// it), which takes no line.
fn field_row(
    ui: &mut Ui,
    cx: &Cx<'_>,
    field: Field,
    enabled: bool,
    disabled_reason: Option<&str>,
    out: &mut Vec<Action>,
) {
    switched_field_row(ui, cx, field, (enabled, disabled_reason), |_, _| {}, out);
}

/// [`field_row`] with `switch` drawn in the field column before the
/// field: the switch of a value that can be off (arc fitting), on the row
/// its label names, as an operation's switched length has it.
fn switched_field_row(
    ui: &mut Ui,
    cx: &Cx<'_>,
    field: Field,
    (enabled, disabled_reason): (bool, Option<&str>),
    switch: impl FnOnce(&mut Ui, &mut Vec<Action>),
    out: &mut Vec<Action>,
) {
    let id = Id::unique(("project.field", field));
    let refused_id = id.with("refused");
    let refused: Option<String> = ui.data(|d| d.get_temp(refused_id));
    let status = field.status(cx.findings);
    let found = field.problems(cx.strings, cx.findings);
    let problems = match &refused {
        Some(reason) => Problems::refused(cx.strings, reason).with(found),
        None => found,
    };
    let label = cx.strings.get(field.label());
    let value = field.text(cx.project);
    // An unset value with an error on it (the stock thickness on a new
    // project) is required: *Required* in the field, the message among
    // its problems (functional 66b; slice 26, #618).
    let required = status
        .filter(|s| refused.is_none() && value.is_empty() && s.tier == Tier::Error)
        .map(|_| cx.strings.get(StrKey::EditorRequired));
    let focused = enabled && take_focus(ui, |path| field.locates(path));
    if focused {
        ui.memory_mut(|m| m.request_focus(id));
    }
    ui.horizontal(|ui| {
        row::label(ui, label, cx.strings.get(field.help()), Some(field.path()));
        switch(ui, out);
        let typed = unit_field(
            ui,
            UnitField {
                id,
                name: label,
                value: &value,
                unit: field.suffix(cx.project.display_units),
                placeholder: "",
                enabled,
                disabled_reason,
                problems: Some(&problems),
                reset: None,
                required,
            },
        );
        if focused {
            typed.response.scroll_to_me(Some(egui::Align::Center));
        }
        if let Some(text) = typed.committed {
            match field.set(cx.project, &text) {
                Ok(command) => {
                    ui.data_mut(|d| d.remove::<String>(refused_id));
                    out.extend(command.map(Action::run));
                }
                Err(e) => {
                    ui.data_mut(|d| d.insert_temp(refused_id, e.at_field()));
                }
            }
        }
    });
}

/// A chosen row: the label and `add`'s control, which marks itself with
/// the problems it is handed: the findings located on the row.
fn choice_row(ui: &mut Ui, cx: &Cx<'_>, choice: Choice, add: impl FnOnce(&mut Ui, &Problems)) {
    let problems = choice.problems(cx.strings, cx.findings);
    let row = ui.horizontal(|ui| {
        row::label(
            ui,
            cx.strings.get(choice.label()),
            cx.strings.get(choice.help()),
            Some(choice.path()),
        );
        add(ui, &problems);
    });
    // A Warnings row about it brings it into view: it has no text to
    // type into.
    if take_focus(ui, |path| path == choice.path()) {
        row.response.scroll_to_me(Some(egui::Align::Center));
    }
}

/// A dropdown's finish: the help its label offered, and the mark of
/// `problems` (the outline, and the glyph inside it before the chevron,
/// where `chosen`, its text, was cut for it).
fn dropdown_mark(
    ui: &Ui,
    dropdown: egui::Response,
    (name, chosen): (&str, &str),
    problems: &Problems,
) -> egui::Response {
    let shape = (dropdown.rect, theme::CONTROL_RADIUS_PX);
    let place = problem::in_dropdown(ui);
    let marked = problem::mark(ui, dropdown, name, problems, Some(shape), place);
    problem::dropdown_whole(ui, marked, chosen)
}

/// A dropdown of `options` with `current` ticked, marked with
/// `problems`: the option picked, if another, and the dropdown's response
/// for its hover text.
fn dropdown<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    name: &str,
    current: T,
    options: &[(T, String)],
    problems: &Problems,
) -> (Option<T>, egui::Response) {
    let selected = options
        .iter()
        .find(|(v, _)| *v == current)
        .map(|(_, label)| label.clone())
        .unwrap_or_default();
    let mut picked = None;
    let width = ui.available_width();
    let response = egui::ComboBox::from_id_salt(id)
        .icon(crate::widgets::icon::combo_chevron)
        .truncate()
        .selected_text(problem::dropdown_text(ui, &selected, width, problems))
        .width(width)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                if ui.selectable_label(*value == current, label).clicked() {
                    picked = Some(*value);
                }
            }
        })
        .response
        .accessible_name(name);
    let response = dropdown_mark(ui, response, (name, &selected), problems);
    (picked.filter(|p| *p != current), response)
}

/// The stock's width, height and thickness, **Sides** under them, then
/// *Fit to shapes*. No section header: the step's title names them.
fn stock(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    for field in [Field::StockWidth, Field::StockHeight, Field::StockThickness] {
        field_row(ui, cx, field, true, None, out);
    }
    went_short(ui, cx, out);
    sides(ui, cx, out);
    fit_row(ui, cx, out);
}

/// Under Thickness, after a change of it in the window
/// (twins-and-through capability 198): each operation whose plain depth
/// went through at the old thickness and does not at the new one, with
/// **Make it Through** for it and, for more than one, for all. One undo
/// step each; in place, no dialog.
fn went_short(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    use dc_app::editor::depth;
    if cx.went_short.is_empty() {
        return;
    }
    let lines: Vec<String> = cx
        .went_short
        .iter()
        .map(|short| depth::went_short_text(cx.strings, cx.project.display_units, short))
        .collect();
    let ids: Vec<dc_project::OperationId> =
        cx.went_short.iter().map(|short| short.op.clone()).collect();
    let mut actions: Vec<(String, Vec<dc_project::OperationId>)> = ids
        .iter()
        .zip(&cx.went_short)
        .map(|(id, short)| {
            (
                format!(
                    "{} · {}",
                    cx.strings.get(StrKey::EditorDepthMakeThrough),
                    short.name
                ),
                vec![id.clone()],
            )
        })
        .collect();
    if ids.len() > 1 {
        actions.push((
            cx.strings.get(StrKey::EditorDepthMakeAllThrough).to_owned(),
            ids.clone(),
        ));
    }
    let buttons: Vec<row::StripButton<'_>> = actions
        .iter()
        .map(|(label, _)| row::StripButton {
            label,
            help: label,
            primary: false,
        })
        .collect();
    let (title, rest) = lines
        .split_first()
        .map_or((String::new(), &[][..]), |(t, r)| (t.clone(), r));
    if let Some(pressed) = row::info_strip(ui, &title, rest, &buttons)
        && let Some((_, chosen)) = actions.get(pressed)
        && let Ok(command) = depth::make_through(cx.project, chosen)
    {
        out.push(Action::run(command));
    }
}

/// **Sides**, under Thickness (two-sided functional spec, capabilities
/// 155 and 157; design, "Visual design → Stock step"): *One* or *Two*,
/// in place, one undo step; with Two, **Turned over**, each flip with
/// its diagram, and under it what must stay put between the sides for
/// the chosen work zero. What validation finds at `stock.sides` marks
/// the row. *One* cannot be chosen while something of the project means
/// nothing with one side: the control is off, and the reason is said
/// under it.
fn sides(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let rows = dc_app::sides::rows(cx.project, cx.strings);
    choice_row(ui, cx, Choice::Sides, |ui, problems| {
        let options = [
            cx.strings.get(StrKey::ProjectSidesOne),
            cx.strings.get(StrKey::ProjectSidesTwo),
        ];
        let selected = usize::from(rows.sides.is_two());
        let shown = problem::with_room(ui, problems, |ui| {
            let width = ui.available_width();
            ui.add_enabled_ui(rows.one_refused.is_none(), |ui| {
                segmented(ui, Id::unique("project.sides"), &options, selected, width)
            })
        });
        let shape = (shown.response.rect, theme::pill(theme::CONTROL_PX));
        let _ = problem::mark(
            ui,
            shown.response,
            cx.strings.get(Choice::Sides.label()),
            problems,
            Some(shape),
            Place::Beside,
        );
        if let Some(picked) = shown.inner {
            out.extend(dc_app::sides::set_two(cx.project, picked == 1).map(Action::run));
        }
    });
    if let Some(reason) = &rows.one_refused {
        row::hint(ui, reason);
    }
    let Some(flip) = rows.sides.flip() else {
        return;
    };
    let row = ui.horizontal(|ui| {
        row::label(
            ui,
            cx.strings.get(StrKey::ProjectSidesTurnedOver),
            cx.strings.get(StrKey::ProjectSidesTurnedOverHelp),
            None,
        );
        let width = ui.available_width();
        crate::widgets::side_switch::flip_choice(ui, cx.strings, flip, width)
    });
    if let Some(picked) = row.inner {
        out.extend(dc_app::sides::set_flip(cx.project, picked).map(Action::run));
    }
    for note in &rows.notes {
        row::hint(ui, note);
    }
    holes_row(ui, cx, out);
}

/// **Add alignment holes** with its Diameter field, in a two-sided
/// project (two-sided functional spec, capability 159; design, "Visual
/// design → Stock step"): the diameter is not a project field and
/// starts at the Drill's tool's, or a quarter inch. No room, or a
/// diameter that is no length, is said at the field; while the project
/// has no pair of holes the hint says so under the button.
fn holes_row(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let units = cx.project.display_units;
    let id = Id::unique("project.holes_diameter");
    let refused_id = id.with("refused");
    let diameter: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| {
        dc_app::units::field_text(dc_app::sides::hole_diameter_mm(cx.project), units)
    });
    let problems = ui
        .data(|d| d.get_temp::<String>(refused_id))
        .map_or_else(Problems::none, |reason| {
            Problems::refused(cx.strings, &reason)
        });
    let label = cx.strings.get(StrKey::ProjectSidesHolesDiameter);
    ui.horizontal(|ui| {
        row::label(
            ui,
            label,
            cx.strings.get(StrKey::ProjectSidesHolesDiameterHelp),
            None,
        );
        if let Some(text) = unit_field(
            ui,
            UnitField {
                id,
                name: label,
                value: &diameter,
                unit: dc_app::units::suffix(units),
                placeholder: "",
                enabled: true,
                disabled_reason: None,
                problems: Some(&problems),
                reset: None,
                required: None,
            },
        )
        .committed
        {
            ui.data_mut(|d| {
                d.insert_temp(id, text);
                d.remove::<String>(refused_id);
            });
        }
    });
    let add = ButtonSpec::new(
        Kind::Secondary,
        cx.strings.get(StrKey::ProjectSidesHolesAdd),
    )
    .tooltip(cx.strings.get(StrKey::ProjectSidesHolesAddHelp));
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        if button(ui, add).clicked() {
            match dc_app::sides::add_alignment_holes(cx.project, cx.strings, &diameter) {
                Ok(command) => {
                    ui.data_mut(|d| d.remove::<String>(refused_id));
                    out.push(Action::run(command));
                }
                Err(e) => {
                    ui.data_mut(|d| d.insert_temp(refused_id, e.at_field()));
                }
            }
        }
    });
    if let Some(hint) = dc_app::sides::alignment_hint(cx.project, cx.strings) {
        row::hint(ui, hint);
    }
}

/// *Fit to shapes* with the margin typed beside it (capability 61). The
/// margin is not a project field; it starts at `init`'s each session.
fn fit_row(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let units = cx.project.display_units;
    let id = Id::unique("project.fit_margin");
    let refused_id = id.with("refused");
    let margin: String = ui
        .data(|d| d.get_temp(id))
        .unwrap_or_else(|| project::fit_margin_text(units));
    // A margin *Fit to shapes* refused marks its field.
    let problems = ui
        .data(|d| d.get_temp::<String>(refused_id))
        .map_or_else(Problems::none, |reason| {
            Problems::refused(cx.strings, &reason)
        });
    let label = cx.strings.get(StrKey::ProjectStockMargin);
    let fit = cx.strings.get(StrKey::ProjectStockFit);
    ui.horizontal(|ui| {
        row::label(
            ui,
            label,
            cx.strings.get(StrKey::ProjectStockMarginHelp),
            None,
        );
        if let Some(text) = unit_field(
            ui,
            UnitField {
                id,
                name: label,
                value: &margin,
                unit: dc_app::units::suffix(units),
                placeholder: "",
                enabled: true,
                disabled_reason: None,
                problems: Some(&problems),
                reset: None,
                required: None,
            },
        )
        .committed
        {
            ui.data_mut(|d| {
                d.insert_temp(id, text);
                d.remove::<String>(refused_id);
            });
        }
    });
    // An action under its field ends where the field does.
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        if button(ui, ButtonSpec::new(Kind::Secondary, fit)).clicked() {
            match project::fit_stock(cx.project, &margin) {
                Ok(command) => out.push(Action::run(command)),
                Err(e) => {
                    ui.data_mut(|d| d.insert_temp(refused_id, e.at_field()));
                }
            }
        }
    });
}

fn origin(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let preset = OriginPreset::of(&cx.project.origin.xy);
    let custom = [Field::OriginX, Field::OriginY];
    let fields: &[Field] = if preset == OriginPreset::Custom {
        &custom
    } else {
        &[]
    };
    let toggled = group(
        ui,
        cx,
        (ORIGIN, None),
        StrKey::ProjectOriginTitle,
        (fields, &[Choice::OriginXy, Choice::OriginZ]),
        |ui| {
            choice_row(ui, cx, Choice::OriginXy, |ui, problems| {
                let options: Vec<(OriginPreset, String)> = OriginPreset::ALL
                    .iter()
                    .map(|p| (*p, cx.strings.get(p.label()).to_owned()))
                    .collect();
                if let (Some(picked), _) = dropdown(
                    ui,
                    "project.origin.xy",
                    cx.strings.get(Choice::OriginXy.label()),
                    preset,
                    &options,
                    problems,
                ) {
                    out.extend(project::set_origin_xy(cx.project, picked).map(Action::run));
                }
            });
            for field in fields {
                field_row(ui, cx, *field, true, None, out);
            }
            choice_row(ui, cx, Choice::OriginZ, |ui, problems| {
                let options = [
                    cx.strings.get(StrKey::ProjectOriginTop),
                    cx.strings.get(StrKey::ProjectOriginBottom),
                ];
                let selected = usize::from(cx.project.origin.z == OriginZ::StockBottom);
                // A pill control has no inside: its glyph is beside it.
                let shown = problem::with_room(ui, problems, |ui| {
                    let width = ui.available_width();
                    ui.scope(|ui| {
                        segmented(
                            ui,
                            Id::unique("project.origin.z"),
                            &options,
                            selected,
                            width,
                        )
                    })
                });
                let shape = (shown.response.rect, theme::pill(theme::CONTROL_PX));
                let _ = problem::mark(
                    ui,
                    shown.response,
                    cx.strings.get(Choice::OriginZ.label()),
                    problems,
                    Some(shape),
                    Place::Beside,
                );
                let picked = shown.inner;
                let z = match picked {
                    Some(0) => Some(OriginZ::StockTop),
                    Some(_) => Some(OriginZ::StockBottom),
                    None => None,
                };
                if let Some(z) = z {
                    out.extend(project::set_origin_z(cx.project, z).map(Action::run));
                }
            });
        },
    );
    out.extend(toggled);
}

fn heights(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let fields = [Field::Clearance, Field::ToolChangeZ, Field::Park];
    let toggled = group(
        ui,
        cx,
        (section_name(Group::Heights), Some(Group::Heights)),
        StrKey::ProjectHeightsTitle,
        (&fields, &[]),
        |ui| {
            field_row(ui, cx, Field::Clearance, true, None, out);
            // Offered where the definition documents G53; a height carried
            // over from another post stays editable so it can be cleared.
            let offer = project::offers(cx.project).tool_change_z;
            let set = cx.project.heights.tool_change_machine_z_mm.is_some();
            let reason = match &offer {
                Offer::Refused { reason } if !set => Some(reason.as_str()),
                _ => None,
            };
            field_row(ui, cx, Field::ToolChangeZ, reason.is_none(), reason, out);
            field_row(ui, cx, Field::Park, true, None, out);
            park_pick(ui, cx);
        },
    );
    out.extend(toggled);
}

/// *Click on the view*, under the park point's field.
fn park_pick(ui: &mut Ui, cx: &Cx<'_>) {
    let armed = park_pick_armed(ui.ctx());
    let picking = cx.strings.get(StrKey::ProjectHeightsPicking);
    // Ends where the field above it does; armed, it shows pressed (the
    // accent pill is the view's one primary button, not a mode's mark).
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        let spec = ButtonSpec::new(Kind::Secondary, cx.strings.get(StrKey::ProjectHeightsPick))
            .icon(Icon::Crosshair, theme::ICON_SMALL_PX)
            .pressed(armed)
            .tooltip(picking);
        if button(ui, spec).clicked() {
            arm_park_pick(ui.ctx(), !armed);
        }
    });
    if armed {
        row::hint(ui, picking);
    }
}

fn tolerances(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let fields = [Field::FlattenTolerance, Field::ArcFitTolerance];
    let toggled = group(
        ui,
        cx,
        (section_name(Group::Tolerances), Some(Group::Tolerances)),
        StrKey::ProjectTolerancesTitle,
        (&fields, &[]),
        |ui| {
            field_row(ui, cx, Field::FlattenTolerance, true, None, out);
            // The switch and its tolerance on the row the label names (it
            // stood on a row of its own with no label); the field dims
            // when arc fitting is off (section 7, "Toggle").
            let on = cx.project.arc_fit_tolerance_mm.is_some();
            let name = cx.strings.get(Field::ArcFitTolerance.label());
            switched_field_row(
                ui,
                cx,
                Field::ArcFitTolerance,
                (on, None),
                |ui, out| {
                    if toggle(ui, on, name).clicked() {
                        out.extend(project::set_arc_fit(cx.project, !on).map(Action::run));
                    }
                },
                out,
            );
        },
    );
    out.extend(toggled);
}

fn post(ui: &mut Ui, state: &FrameState<'_>, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let fields = [
        Field::FileExtension,
        Field::SpindleDwell,
        Field::DecimalsMm,
        Field::DecimalsInch,
        Field::MaxToolNumber,
    ];
    // How several tools are written is the Export step's Programs
    // control ([`programs`]), the one place for it.
    let choices = [
        Choice::Post,
        Choice::SpindleControl,
        Choice::CannedCycles,
        Choice::FirstTool,
        Choice::ToolNumbers,
    ];
    let toggled = group(
        ui,
        cx,
        (section_name(Group::Post), Some(Group::Post)),
        StrKey::ProjectPostTitle,
        (&fields, &choices),
        |ui| {
            controller(ui, state, cx, out);
            field_row(ui, cx, Field::FileExtension, true, None, out);
            choice_row(ui, cx, Choice::SpindleControl, |ui, problems| {
                let options = [
                    (
                        SpindleControl::Automatic,
                        cx.strings.get(StrKey::ProjectPostAutomatic).to_owned(),
                    ),
                    (
                        SpindleControl::Manual,
                        cx.strings.get(StrKey::ProjectPostManual).to_owned(),
                    ),
                ];
                let current = cx.project.post_processor.spindle_control;
                if let (Some(picked), _) = dropdown(
                    ui,
                    "project.post.spindle",
                    cx.strings.get(Choice::SpindleControl.label()),
                    current,
                    &options,
                    problems,
                ) {
                    out.extend(project::set_spindle_control(cx.project, picked).map(Action::run));
                }
            });
            field_row(ui, cx, Field::SpindleDwell, true, None, out);
            field_row(ui, cx, Field::DecimalsMm, true, None, out);
            field_row(ui, cx, Field::DecimalsInch, true, None, out);
            canned_cycles(ui, cx, out);
            first_tool(ui, cx, out);
            tool_numbers(ui, cx, out);
            new_projects(ui, state, cx, out);
        },
    );
    out.extend(toggled);
}

/// *Use for new projects* (capability 51a): makes the project's
/// controller and settings what *New*, *New from drawing* and *New from
/// picture* start with. Once they are, a note says so in its place.
fn new_projects(ui: &mut Ui, state: &FrameState<'_>, cx: &Cx<'_>, out: &mut Vec<Action>) {
    if state
        .app
        .prefs()
        .is_new_project_machine(&cx.project.post_processor)
    {
        row::hint(ui, cx.strings.get(StrKey::ProjectPostNewProjectsSet));
        return;
    }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        let label = cx.strings.get(StrKey::ProjectPostNewProjects);
        let spec = ButtonSpec::new(Kind::Secondary, label)
            .tooltip(cx.strings.get(StrKey::ProjectPostNewProjectsHelp));
        if button(ui, spec).clicked() {
            out.push(Action::UseForNewProjects);
        }
    });
}

/// The Controller list: the six bundled definitions at their latest
/// version. That the project is on an older one (a hint) and what the
/// last switch reset (warnings) are the dropdown's problems, with what
/// validation locates on it: its outline and glyph, the words in its
/// tooltip. They are the window's own, with no row in the drawer.
fn controller(ui: &mut Ui, state: &FrameState<'_>, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let posts = project::posts().unwrap_or_default();
    let current = cx.project.post_processor.id.as_str();
    let options: Vec<(&str, String)> = posts
        .iter()
        .map(|p| {
            let label = if p.id == current {
                project::post_label(cx.strings, cx.project)
            } else {
                cx.strings.fmt(
                    StrKey::ProjectPostVersionLatest,
                    &[("name", &p.name), ("version", &p.version.to_string())],
                )
            };
            (p.id, label)
        })
        .collect();
    // What the last switch reset, then the older version, after what
    // validation says of the row.
    let mut own = Problems::none();
    for message in project::reset_messages(cx.strings, cx.project, state.app.last_resets()) {
        own = own.with(Problems::said(cx.strings, Tier::Warning, &message));
    }
    if let Some(latest) = project::newer_version(cx.project) {
        let version = cx.project.post_processor.definition_version.to_string();
        let older = cx.strings.fmt(
            StrKey::ProjectPostOlder,
            &[("version", &version), ("latest", &latest.to_string())],
        );
        own = own.with(Problems::said(cx.strings, Tier::Hint, &older));
    }
    choice_row(ui, cx, Choice::Post, |ui, problems| {
        let problems = problems.clone().with(own);
        let width = ui.available_width();
        let mut picked = None;
        let name = cx.strings.get(Choice::Post.label());
        let combo = egui::ComboBox::from_id_salt("project.post.id")
            .icon(crate::widgets::icon::combo_chevron)
            .truncate()
            .selected_text(problem::dropdown_text(
                ui,
                &project::post_label(cx.strings, cx.project),
                width,
                &problems,
            ))
            .width(width)
            .show_ui(ui, |ui| {
                for (id, label) in &options {
                    if ui.selectable_label(*id == current, label).clicked() {
                        picked = Some(*id);
                    }
                }
            })
            .response
            .accessible_name(name);
        let chosen = project::post_label(cx.strings, cx.project);
        let _ = dropdown_mark(ui, combo, (name, &chosen), &problems);
        if let Some(id) = picked {
            out.extend(project::switch_post(cx.project, id).map(Action::run));
        }
    });
    // What a switch keeps: a note, there whatever the last switch did, so
    // the rows under it never move.
    row::hint(ui, cx.strings.get(StrKey::ProjectPostKeeps));
}

/// **Programs** (capability 77): how a project that cuts with several
/// tools is written, *One program per tool* or *One program for all
/// tools*. It is the project's own setting (`tool_change_mode`), set
/// here and nowhere else, an undoable change the user saves or not; the
/// app has no override for one export. *One program for all tools* is
/// listed on every controller and is off, with validation's reason as
/// its tooltip, where the post-processor has no tool-change stop.
pub(crate) fn programs(ui: &mut Ui, state: &FrameState<'_>, out: &mut Vec<Action>) {
    let cx = &cx(state);
    let name = cx.strings.get(Choice::ToolChangeMode.label());
    let offered = project::tool_change_modes(cx.project);
    let refusal = match project::offers(cx.project).m6 {
        Offer::Refused { reason } => Some(reason),
        Offer::Offered => None,
    };
    let label_of = |mode: ToolChangeMode| {
        cx.strings.get(match mode {
            ToolChangeMode::SeparatePrograms => StrKey::ProjectPostSeparate,
            ToolChangeMode::M6 => StrKey::ProjectPostM6,
        })
    };
    let current = cx.project.post_processor.tool_change_mode;
    choice_row(ui, cx, Choice::ToolChangeMode, |ui, problems| {
        let mut picked = None;
        let width = ui.available_width();
        let combo = egui::ComboBox::from_id_salt("export.programs")
            .icon(crate::widgets::icon::combo_chevron)
            .truncate()
            .selected_text(problem::dropdown_text(
                ui,
                label_of(current),
                width,
                problems,
            ))
            .width(width)
            .show_ui(ui, |ui| {
                for mode in [ToolChangeMode::SeparatePrograms, ToolChangeMode::M6] {
                    let response = ui.add_enabled(
                        offered.contains(&mode),
                        egui::Button::selectable(mode == current, label_of(mode)),
                    );
                    if let (false, Some(reason)) = (offered.contains(&mode), &refusal) {
                        let _ = response.on_disabled_hover_text(reason);
                    } else if response.clicked() {
                        picked = Some(mode);
                    }
                }
            })
            .response
            .accessible_name(name);
        let _ = dropdown_mark(ui, combo, (name, label_of(current)), problems);
        if let Some(mode) = picked.filter(|mode| *mode != current) {
            out.extend(project::set_tool_change_mode(cx.project, mode).map(Action::run));
        }
    });
}

/// The canned-cycles checkbox where the definition has them; elsewhere a
/// note in its place, unless the file has them on and needs to clear it.
fn canned_cycles(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let on = cx.project.post_processor.use_canned_cycles;
    let offer = project::offers(cx.project).canned_cycles;
    if let (Offer::Refused { .. }, false) = (&offer, on) {
        let name = cx.project.post_processor.definition().map_or_else(
            |_| cx.project.post_processor.id.clone(),
            |d| d.post_processor().name.clone(),
        );
        ui.horizontal(|ui| {
            row::label(
                ui,
                cx.strings.get(Choice::CannedCycles.label()),
                cx.strings.get(Choice::CannedCycles.help()),
                Some(Choice::CannedCycles.path()),
            );
        });
        row::hint(
            ui,
            &cx.strings
                .fmt(StrKey::ProjectPostNoCanned, &[("name", &name)]),
        );
        return;
    }
    choice_row(ui, cx, Choice::CannedCycles, |ui, problems| {
        let mut checked = on;
        let name = cx.strings.get(Choice::CannedCycles.label());
        let ticked = ui
            .scope(|ui| checkbox(ui, "project.canned_cycles", &mut checked, ""))
            .inner
            .accessible_name(name);
        // A checkbox has no inside: the glyph is beside it.
        let shape = crate::widgets::checkbox::box_of(&ticked, false);
        if problem::mark(ui, ticked, name, problems, Some(shape), Place::Beside).changed() {
            out.extend(project::set_canned_cycles(cx.project, checked).map(Action::run));
        }
    });
}

/// **First tool** (format 32): how one program for all tools starts with
/// its first bit, silently with `M61` or with the tool-change stop every
/// later bit gets. Shown only where the definition has a tool-change stop
/// (`M6`), or where the file asks for the stop and needs to clear it; on
/// every other controller no program changes tools, so there is nothing
/// to choose.
fn first_tool(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let offered = project::first_tool_modes(cx.project);
    if offered.len() < 2 {
        return;
    }
    choice_row(ui, cx, Choice::FirstTool, |ui, problems| {
        let options = [
            (
                FirstToolMode::SetCurrent,
                cx.strings.get(StrKey::ProjectPostFirstToolSet).to_owned(),
            ),
            (
                FirstToolMode::ToolChange,
                cx.strings
                    .get(StrKey::ProjectPostFirstToolChange)
                    .to_owned(),
            ),
        ];
        let current = cx.project.post_processor.first_tool;
        if let (Some(picked), _) = dropdown(
            ui,
            "project.post.first_tool",
            cx.strings.get(Choice::FirstTool.label()),
            current,
            &options,
            problems,
        ) && picked != current
        {
            out.extend(project::set_first_tool(cx.project, picked).map(Action::run));
        }
    });
}

/// **Tool numbers** and **Highest tool number** (format 32): which `T`
/// numbers one program for all tools writes, and the highest the
/// controller's tool table holds. Shown, like **First tool**, only where
/// the definition has a tool-change stop (`M6`): no other program writes
/// a `T` word. The limit is also shown wherever the file sets one, so it
/// can be cleared.
fn tool_numbers(ui: &mut Ui, cx: &Cx<'_>, out: &mut Vec<Action>) {
    let offered = project::offers(cx.project).first_tool_change == Offer::Offered;
    if offered {
        choice_row(ui, cx, Choice::ToolNumbers, |ui, problems| {
            let options = [
                (
                    ToolNumbering::InCutOrder,
                    cx.strings
                        .get(StrKey::ProjectPostToolNumbersCutOrder)
                        .to_owned(),
                ),
                (
                    ToolNumbering::AsNumbered,
                    cx.strings
                        .get(StrKey::ProjectPostToolNumbersAsNumbered)
                        .to_owned(),
                ),
            ];
            let current = cx.project.post_processor.tool_numbers;
            if let (Some(picked), _) = dropdown(
                ui,
                "project.post.tool_numbers",
                cx.strings.get(Choice::ToolNumbers.label()),
                current,
                &options,
                problems,
            ) && picked != current
            {
                out.extend(project::set_tool_numbers(cx.project, picked).map(Action::run));
            }
        });
    }
    if offered || cx.project.post_processor.max_tool_number.is_some() {
        field_row(ui, cx, Field::MaxToolNumber, true, None, out);
    }
}

/// The command a click on the Viewport at `at_mm` makes while the park
/// pick is armed, for the Viewport to hand to the window.
pub(crate) fn park_at(project: &Project, at_mm: dc_geometry::Point) -> Option<Command> {
    project::set_park(project, at_mm)
}
