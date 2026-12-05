// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The tool bar (functional spec, phase 5, capabilities 81 and 83): while
//! a drawing tool is armed, a raised bar floating under the Viewport's
//! top pills, centred, with the tool's name, one line saying what the
//! next click does, the tool's choices, the sizes of the step in hand as
//! fields, and **Done** where a shape can be finished early.
//!
//! Everything it shows is `dc_app::App::tool_bar`'s. A field holds what
//! the pointer gives until a value is typed in it; the typed value is
//! pinned and goes to the tool as [`Event::Field`]. `Enter` in a field
//! writes the field and goes on to the next field not yet typed in, as
//! Tab does; in the last such field it commits the step with the fields
//! as they read (the testers of 0.6.0-alpha.1 typed X, Enter, Y, Enter,
//! and the first Enter placed the corner with Y wherever the pointer
//! was). `Escape` in a pinned field unpins it. `Tab` from the drawing
//! (the Viewport focused, or nothing) goes to the bar's first field.

use dc_app::problems::Problems;
use dc_app::tool::{Event, Key as ToolKey, Quantity, ToolBar};
use dc_app::{StrKey, Tool, units};
use eframe::egui::{self, Id, Key, Rect, Sense, Stroke, TextStyle, Ui, UiBuilder};

use crate::shell::theme::{self, Palette};
use crate::shell::window::{Action, FrameState};
use crate::widgets::button::{ButtonSpec, Kind, button, text};
use crate::widgets::segmented::{fitting_width, segmented_with_help};
use crate::widgets::unit_field::{UnitField, field as unit_field};

/// The bar's height, px: a control and the padding round it.
const BAR_PX: f32 = 48.0;
/// The room two rows of the bar take under the pills, px: what Fit
/// leaves clear while a drawing tool is armed. A Rectangle's or a
/// Polygon's bar, with its options, is two rows in a Viewport of the
/// usual width; the Gear's third lies over the stock's top.
pub(super) const ROOM_PX: f32 = ABOVE_PX + BAR_PX + ROW_GAP_PX + theme::CONTROL_PX;
/// The bar's padding, px.
const PADDING_PX: f32 = 8.0;
/// The gap between the bar's parts, px.
const GAP_PX: f32 = 12.0;
/// The gap between a field's label and the field, px.
const LABEL_GAP_PX: f32 = 6.0;
/// A length field's width, px.
const FIELD_PX: f32 = 96.0;
/// A count's or an angle's field, px.
const SHORT_FIELD_PX: f32 = 72.0;
/// One option of a choice, px wide.
const OPTION_PX: f32 = 76.0;
/// The gap between the bar's rows when it wraps, px.
const ROW_GAP_PX: f32 = 6.0;
/// The gap between the bar and the pills above it, px.
const ABOVE_PX: f32 = 8.0;

/// Where what the bar measured is kept between frames: its size, to
/// centre it and to paint its surface under what it holds, and its
/// parts' widths, to break it into rows.
fn measured_id() -> Id {
    Id::unique("dc.viewport.tool_bar.measured")
}

/// Where the field an Enter went on to waits for the next frame.
fn next_field_id() -> Id {
    Id::unique("dc.viewport.tool_bar.enter_next")
}

/// The id of the bar's field for `field`.
fn field_id(field: dc_app::tool::SizeField) -> Id {
    Id::unique(("dc.viewport.tool_bar.field", field))
}

/// The unit a field of `quantity` shows after its value.
const fn unit(quantity: Quantity, units: dc_project::Units) -> &'static str {
    match quantity {
        Quantity::Length => units::suffix(units),
        Quantity::Angle => "°",
        Quantity::Count => "",
        Quantity::Percent => "%",
    }
}

/// The name of the tool in `bar`.
fn name(strings: &dc_app::Strings, bar: &ToolBar) -> String {
    match bar.tool {
        Tool::Draw(drawing) => strings.get(drawing.name()).to_owned(),
        Tool::Nodes => strings.get(StrKey::AppViewportNodes).to_owned(),
        Tool::Trim => strings.get(StrKey::AppViewportTrim).to_owned(),
        Tool::Adjust(dc_app::tool::Adjust::Offset) => {
            strings.get(StrKey::AdjustNameOffset).to_owned()
        }
        Tool::Adjust(dc_app::tool::Adjust::FilletCorners) => {
            strings.get(StrKey::AdjustNameFillet).to_owned()
        }
        Tool::Adjust(dc_app::tool::Adjust::Join) => strings.get(StrKey::AdjustNameJoin).to_owned(),
        Tool::Adjust(dc_app::tool::Adjust::Array) => {
            strings.get(StrKey::AdjustNameArray).to_owned()
        }
        Tool::Adjust(dc_app::tool::Adjust::PictureScale) => {
            strings.get(StrKey::ScaleName).to_owned()
        }
        Tool::Adjust(dc_app::tool::Adjust::Mirror) => strings.get(StrKey::MirrorName).to_owned(),
        Tool::Measure => strings.get(StrKey::AppViewportMeasure).to_owned(),
        Tool::Select | Tool::Tab => String::new(),
    }
}

/// A reading: its label, then what it reads, which nobody types. The
/// two are one thing to a screen reader, *Distance 50 mm*.
fn reading_part(ui: &mut Ui, reading: &dc_app::tool::Reading) {
    let palette = Palette::current(ui);
    ui.spacing_mut().item_spacing.x = 6.0;
    let label = text(ui, &reading.label, TextStyle::Small, palette.text_secondary);
    let value = text(ui, &reading.text, TextStyle::Body, palette.text_primary);
    let whole = format!("{} {}", reading.label, reading.text);
    value.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &whole));
    let _ = label.union(value).on_hover_text(&reading.help);
    ui.add_space(4.0);
}

/// One part of the bar, which stays whole when the bar wraps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// The tool's name and what the next click does.
    Head,
    /// The words of a text: a field of several lines.
    Words,
    /// The choice at this index.
    Choice(usize),
    /// The field at this index, with its label.
    Field(usize),
    /// The button at this index: one of the tool's actions.
    Action(usize),
    /// The reading at this index: a label and what it reads.
    Reading(usize),
    /// The note and **Done**.
    Tail,
}

/// What the bar measured in the last frame: its size, and each part's
/// width, by which this frame breaks it into rows.
#[derive(Debug, Clone, PartialEq, Default)]
struct Measured {
    size: egui::Vec2,
    parts: Vec<(Part, f32)>,
}

/// `parts` in rows no wider than `room_px`, by the widths measured in the
/// last frame; a part not measured yet goes on the row in hand.
fn rows(parts: &[Part], measured: &Measured, room_px: f32) -> Vec<Vec<Part>> {
    let mut rows: Vec<Vec<Part>> = vec![Vec::new()];
    let mut used = 0.0;
    for &part in parts {
        let width = measured
            .parts
            .iter()
            .find(|(measured, _)| *measured == part)
            .map_or(0.0, |(_, width)| *width);
        let fits = used + width <= room_px;
        if let Some(row) = rows.last_mut()
            && (fits || row.is_empty())
        {
            row.push(part);
            used += width + GAP_PX;
        } else {
            rows.push(vec![part]);
            used = width + GAP_PX;
        }
    }
    rows
}

/// Selects all of `text` in the field `id`: a size is typed over what the
/// pointer gave, so the field's text is selected as it takes the
/// keyboard.
fn select_all(ctx: &egui::Context, id: Id, text: &str) {
    let mut edit = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    edit.cursor
        .set_char_range(Some(egui::text::CCursorRange::select_all_str(text)));
    edit.store(ctx, id);
}

/// Draws one field of the bar, with its label; what it tells the tool.
fn field_part(
    ui: &mut Ui,
    state: &FrameState<'_>,
    row: &dc_app::tool::SizeRow,
    ((entered, escaped), next): ((bool, bool), Option<&dc_app::tool::SizeRow>),
    out: &mut Vec<Action>,
) {
    let strings = state.app.strings();
    let id = field_id(row.field);
    let wide = match row.quantity {
        Quantity::Length => FIELD_PX,
        Quantity::Angle | Quantity::Count | Quantity::Percent => SHORT_FIELD_PX,
    };
    let problems = row
        .problem
        .as_deref()
        .map(|why| Problems::refused(strings, why));
    ui.spacing_mut().item_spacing.x = LABEL_GAP_PX;
    let label = crate::widgets::row::inline_label(ui, &row.label, &row.help);
    let output = ui
        .allocate_ui_with_layout(
            egui::vec2(wide, theme::CONTROL_PX),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(wide);
                unit_field(
                    ui,
                    UnitField {
                        problems: problems.as_ref(),
                        ..UnitField::new(
                            id,
                            &row.label,
                            &row.text,
                            unit(row.quantity, state.app.project().display_units),
                        )
                    },
                )
            },
        )
        .inner;
    let left = output.response.lost_focus();
    if output.response.gained_focus() {
        select_all(ui.ctx(), id, &output.text);
    }
    let _ = output.response.labelled_by(label.id);
    if let Some(typed) = output.committed {
        out.push(Action::Tool(Event::Field {
            field: row.field,
            text: typed,
        }));
    } else if left && escaped && row.pinned {
        // Escape in a pinned field gives it back to the pointer.
        out.push(Action::Tool(Event::Field {
            field: row.field,
            text: String::new(),
        }));
    }
    // Enter writes the field, then goes on to the next field not yet
    // typed in, or, from the last, commits the step as it reads; in an
    // option's field it writes the option and no more.
    if left && entered && !row.option {
        match next {
            // On the next frame: given now, the next field would take
            // this frame's Enter too and give the focus up again.
            Some(next) => {
                ui.data_mut(|d| d.insert_temp(next_field_id(), next.field));
                ui.ctx().request_repaint();
            }
            None => out.push(Action::Tool(Event::Key(ToolKey::Enter))),
        }
    }
}

/// What a list that drops down was asked for.
pub(crate) enum ListPick {
    /// One of its options.
    Option(dc_app::tool::ToolOption),
    /// *Add font…*, the last row of a list of fonts.
    AddFont,
}

/// A choice with more options than fit side by side, as a list that
/// drops down (the fonts): `width` wide, the chosen one shown, a dash
/// when none of the list is chosen (a text whose font is not on this
/// computer). A list of fonts ends with *Add font…*.
pub(crate) fn list_choice(
    ui: &mut Ui,
    strings: &dc_app::Strings,
    choice: &dc_app::tool::Choice,
    width: f32,
) -> (Option<ListPick>, egui::Response) {
    use dc_app::tool::ToolOption;
    let shown = choice
        .options
        .get(choice.selected)
        .map_or("—", |option| option.label.as_str());
    let fonts = choice
        .options
        .iter()
        .any(|option| matches!(option.option, ToolOption::Font(_)));
    let mut picked = None;
    let response = egui::ComboBox::from_id_salt(("dc.list_choice", choice.label.as_str()))
        .icon(crate::widgets::icon::combo_chevron)
        .truncate()
        .selected_text(shown)
        .width(width)
        // Tall enough for the bundled fonts and *Add font…* without
        // scrolling; a longer list scrolls.
        .height(LIST_HEIGHT_PX)
        .show_ui(ui, |ui| {
            for (index, option) in choice.options.iter().enumerate() {
                if ui
                    .selectable_label(index == choice.selected, &option.label)
                    .clicked()
                {
                    picked = Some(ListPick::Option(option.option.clone()));
                }
            }
            if fonts {
                ui.separator();
                if ui.button(strings.get(StrKey::TextAddFont)).clicked() {
                    picked = Some(ListPick::AddFont);
                    ui.close();
                }
            }
        })
        .response
        .accessible_name(&choice.label)
        .on_hover_text(&choice.help);
    (picked, response)
}

/// The width of the bar's Font list.
const LIST_PX: f32 = 168.0;
/// The most a list that drops down shows before it scrolls.
const LIST_HEIGHT_PX: f32 = 420.0;
/// The width of the bar's words field.
const WORDS_PX: f32 = 220.0;

/// The id of the bar's words field.
fn words_id() -> Id {
    Id::unique("dc.viewport.tool_bar.words")
}

/// Draws the words of a text: a field of several lines, which takes the
/// keyboard as it appears. Each change is told to the tool, so the
/// preview follows the typing; `Enter` starts a line and `Ctrl`/`⌘
/// Enter` is Done.
fn words_part(ui: &mut Ui, row: &dc_app::tool::TextRow, fresh: bool, out: &mut Vec<Action>) {
    let id = words_id();
    ui.spacing_mut().item_spacing.x = LABEL_GAP_PX;
    let label = crate::widgets::row::inline_label(ui, &row.label, &row.help);
    if ui.memory(|m| m.has_focus(id))
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Enter))
    {
        out.push(Action::Tool(Event::Done));
    }
    let mut words = row.text.clone();
    let edit = ui.add(
        egui::TextEdit::multiline(&mut words)
            .id(id)
            .font(TextStyle::Body)
            .desired_width(WORDS_PX)
            .desired_rows(1),
    );
    let edit = edit.accessible_name(&row.label).labelled_by(label.id);
    // The field appears in the frame of the click that placed the text,
    // and egui takes the keyboard from a field when a click lands
    // elsewhere: it is asked for once that click is over.
    let wanted_id = id.with("wants_focus");
    let wanted = fresh || ui.data(|d| d.get_temp::<bool>(wanted_id)).unwrap_or(false);
    let clicking = ui.input(|i| i.pointer.any_down() || i.pointer.any_click());
    if wanted && !clicking {
        edit.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(wanted_id, wanted && clicking));
    if wanted && clicking {
        ui.ctx().request_repaint();
    }
    if edit.changed() {
        out.push(Action::Tool(Event::Text(words)));
    }
}

/// Draws one choice of the bar, with its label.
fn choice_part(
    ui: &mut Ui,
    strings: &dc_app::Strings,
    choice: &dc_app::tool::Choice,
    out: &mut Vec<Action>,
) {
    if choice.list {
        ui.spacing_mut().item_spacing.x = LABEL_GAP_PX;
        let label = crate::widgets::row::inline_label(ui, &choice.label, &choice.help);
        let (picked, response) = list_choice(ui, strings, choice, LIST_PX);
        let _ = response.labelled_by(label.id);
        match picked {
            Some(ListPick::Option(option)) => out.push(Action::Tool(Event::Option(option))),
            Some(ListPick::AddFont) => out.push(Action::AddFont),
            None => {}
        }
        return;
    }
    let labels: Vec<&str> = choice.options.iter().map(|o| o.label.as_str()).collect();
    let helps: Vec<Option<&str>> = choice.options.iter().map(|o| o.help(strings)).collect();
    #[allow(
        clippy::cast_precision_loss,
        reason = "a choice has two or three options"
    )]
    let even = OPTION_PX * labels.len() as f32;
    // Wider where a label would not fit its share: *Circumscribed* is
    // wider than an option's usual width.
    let wide = even.max(fitting_width(ui, &labels));
    ui.spacing_mut().item_spacing.x = LABEL_GAP_PX;
    let label = crate::widgets::row::inline_label(ui, &choice.label, &choice.help);
    let shown = ui.scope(|ui| {
        segmented_with_help(
            ui,
            Id::unique(("dc.viewport.tool_bar.choice", choice.label.as_str())),
            (&labels, &helps),
            choice.selected,
            wide,
        )
    });
    let _ = shown.response.labelled_by(label.id);
    if let Some(option) = shown.inner.and_then(|i| choice.options.get(i)) {
        out.push(Action::Tool(Event::Option(option.option.clone())));
    }
}

/// Draws the bar for the armed tool under `top`, centred on `pane`;
/// its rectangle, when there is one. A bar with more than fits across
/// the pane (the Gear tool's sizes) breaks into rows, a label and its
/// control staying together.
pub(super) fn show(
    ui: &mut Ui,
    pane: Rect,
    top: f32,
    to_first_field: bool,
    state: &FrameState<'_>,
    out: &mut Vec<Action>,
) -> Option<Rect> {
    let app = state.app;
    let bar = app.tool_bar()?;
    let palette = Palette::current(ui);
    let strings = app.strings();
    // Centred in the pane, and clear of the tool strip at its left.
    let room = pane.width() - 2.0 * super::controls::STRIP_CLEAR_PX;
    let inner_room = room - 2.0 * PADDING_PX;
    // The bar is as large as what it held in the last frame.
    let last = ui
        .data(|d| d.get_temp::<Measured>(measured_id()))
        .unwrap_or_else(|| Measured {
            size: egui::vec2(room.min(480.0), BAR_PX),
            parts: Vec::new(),
        });
    let size = egui::vec2(last.size.x.min(room), last.size.y);
    let rect = Rect::from_min_size(
        egui::pos2(pane.center().x - size.x / 2.0, top + ABOVE_PX),
        size,
    );
    // It takes the clicks on it, so none reaches the drawing under it.
    ui.interact(
        rect,
        Id::unique("dc.viewport.tool_bar"),
        Sense::click_and_drag(),
    );
    let painter = ui.painter_at(rect.expand(32.0).intersect(pane));
    painter.add(theme::shadow(palette).as_shape(rect, theme::CARD_RADIUS_PX));
    painter.rect(
        rect,
        theme::CARD_RADIUS_PX,
        palette.surface_raised,
        Stroke::new(1.0, palette.border_default),
        egui::StrokeKind::Inside,
    );

    let mut parts = vec![Part::Head];
    // The words field takes the keyboard on the frame it appears.
    let had_words: bool = ui
        .data(|d| d.get_temp(words_id().with("shown")))
        .unwrap_or(false);
    ui.data_mut(|d| d.insert_temp(words_id().with("shown"), bar.text.is_some()));
    let fresh_words = bar.text.is_some() && !had_words;
    if bar.text.is_some() {
        parts.push(Part::Words);
    }
    parts.extend((0..bar.choices.len()).map(Part::Choice));
    parts.extend((0..bar.fields.len()).map(Part::Field));
    parts.extend((0..bar.actions.len()).map(Part::Action));
    parts.extend((0..bar.readings.len()).map(Part::Reading));
    if bar.note.is_some() || bar.can_finish {
        parts.push(Part::Tail);
    }
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt("dc.viewport.tool_bar.ui")
            .max_rect(rect.shrink(PADDING_PX))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(pane);
    child.spacing_mut().item_spacing = egui::vec2(GAP_PX, ROW_GAP_PX);
    let keys = child.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    let mut widths: Vec<(Part, f32)> = Vec::with_capacity(parts.len());
    let mut widest: f32 = 0.0;
    for row in rows(&parts, &last, inner_room) {
        let drawn = child.horizontal(|ui| {
            ui.set_min_height(theme::CONTROL_PX);
            for part in row {
                let shown = ui.horizontal(|ui| {
                    ui.set_min_height(theme::CONTROL_PX);
                    match part {
                        Part::Head => {
                            ui.add_space(4.0);
                            text(
                                ui,
                                &name(strings, &bar),
                                TextStyle::Button,
                                palette.text_primary,
                            );
                            let prompt =
                                text(ui, &bar.prompt, TextStyle::Body, palette.text_secondary);
                            prompt.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Label, true, &bar.prompt)
                            });
                        }
                        Part::Words => {
                            if let Some(row) = &bar.text {
                                words_part(ui, row, fresh_words, out);
                            }
                        }
                        Part::Choice(index) => {
                            if let Some(choice) = bar.choices.get(index) {
                                choice_part(ui, strings, choice, out);
                            }
                        }
                        Part::Field(index) => {
                            if let Some(row) = bar.fields.get(index) {
                                // Where Enter goes on to: the next field
                                // still following the pointer.
                                let next = bar
                                    .fields
                                    .iter()
                                    .skip(index + 1)
                                    .find(|next| !next.pinned && !next.option);
                                field_part(ui, state, row, (keys, next), out);
                            }
                        }
                        Part::Action(index) => {
                            if let Some(action) = bar.actions.get(index) {
                                let spec = ButtonSpec::new(Kind::Secondary, &action.label)
                                    .height(theme::CONTROL_PX)
                                    .tooltip(&action.help)
                                    .enabled(action.enabled);
                                if button(ui, spec).clicked() {
                                    out.push(Action::Tool(Event::Node(action.action)));
                                }
                            }
                        }
                        Part::Reading(index) => {
                            if let Some(reading) = bar.readings.get(index) {
                                reading_part(ui, reading);
                            }
                        }
                        Part::Tail => {
                            if let Some(note) = &bar.note {
                                text(ui, note, TextStyle::Small, palette.text_secondary);
                            }
                            if bar.can_finish {
                                let done =
                                    ButtonSpec::new(Kind::Primary, strings.get(StrKey::DrawDone))
                                        .height(theme::CONTROL_PX)
                                        .tooltip(strings.get(StrKey::DrawDoneHint));
                                if button(ui, done).clicked() {
                                    out.push(Action::Tool(Event::Done));
                                }
                            }
                        }
                    }
                });
                widths.push((part, shown.response.rect.width()));
            }
        });
        widest = widest.max(drawn.response.rect.width());
    }

    // Tab from the drawing goes to the first field, whatever egui's own
    // walk gave the focus to on its way here.
    // The field an Enter went on to, a frame ago.
    let pending = ui.data_mut(|d| {
        let field = d.get_temp::<dc_app::tool::SizeField>(next_field_id());
        d.remove::<dc_app::tool::SizeField>(next_field_id());
        field
    });
    if let Some(field) = pending
        && let Some(next) = bar.fields.iter().find(|row| row.field == field)
    {
        let id = field_id(next.field);
        ui.memory_mut(|m| m.request_focus(id));
        select_all(ui.ctx(), id, &next.text);
    }
    if to_first_field && let Some(first) = bar.fields.first() {
        let id = field_id(first.field);
        ui.memory_mut(|m| m.request_focus(id));
        select_all(ui.ctx(), id, &first.text);
        crate::shell::focus::tab_taken(ui.ctx());
    }

    // The bar is as large as what it holds, from the next frame on.
    let measured = Measured {
        size: egui::vec2(
            widest + 2.0 * PADDING_PX + 4.0,
            child.min_rect().height() + 2.0 * PADDING_PX,
        ),
        parts: widths,
    };
    let settled = (measured.size - last.size).abs().max_elem() <= 0.5
        && measured.parts.len() == last.parts.len()
        && measured
            .parts
            .iter()
            .zip(&last.parts)
            .all(|(now, was)| now.0 == was.0 && (now.1 - was.1).abs() <= 0.5);
    if !settled {
        ui.data_mut(|d| d.insert_temp(measured_id(), measured));
        ui.ctx().request_repaint();
    }
    Some(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar that fits is one row; one that does not breaks where the
    /// row is full, and a part wider than the room has a row to itself.
    #[test]
    fn a_bar_breaks_into_rows_where_it_is_full() {
        let parts = [Part::Head, Part::Field(0), Part::Field(1), Part::Tail];
        let measured = Measured {
            size: egui::Vec2::ZERO,
            parts: vec![
                (Part::Head, 200.0),
                (Part::Field(0), 120.0),
                (Part::Field(1), 120.0),
                (Part::Tail, 60.0),
            ],
        };
        assert_eq!(rows(&parts, &measured, 600.0), [parts.to_vec()]);
        assert_eq!(
            rows(&parts, &measured, 340.0),
            [
                vec![Part::Head, Part::Field(0)],
                vec![Part::Field(1), Part::Tail]
            ]
        );
        assert_eq!(rows(&parts, &measured, 100.0).len(), 4);
        // Not measured yet: all on one row, to be measured.
        assert_eq!(rows(&parts, &Measured::default(), 100.0), [parts.to_vec()]);
    }
}
