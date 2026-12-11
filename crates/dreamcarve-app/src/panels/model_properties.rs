// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Properties of a model (phase 7 functional spec, capabilities 131 and
//! 132; `docs/specs/phase-7/design.md`, "Visual design"): the section
//! that stands above the placement fields while the one selected
//! instance places a model, as a drawn shape's sizes do.
//!
//! A mesh shows its **Size** along X, Y and Z, with a lock at their
//! right that scales the model as a whole while it is closed; **Top**,
//! with **Bottom** read back under it; **Turn** about X and about Y,
//! each with buttons a quarter turn either way, and *Reset*; and how it
//! was stood when it was added: its units, its up axis and the flip. A
//! heightmap shows its **Width** and **Height**, with the link that
//! keeps the picture's proportions; **Top**; its **Depth** and
//! **Invert** (the maintainer's decision of 2026-12-09, which replaced
//! White at and Black at); its **Curve** and its **Smoothing**.
//!
//! The rows and their commands are `dc_app::models`'; each edit is one
//! `SetModel`, and a value it refuses stays in its field with the
//! reason, as every refused number does. A model standing above the stock top or
//! reaching below its bottom is allowed: validation's warning marks Top,
//! or stands under Bottom.
//!
//! In a two-sided project, *Centre in thickness* stands under Bottom,
//! with the stock above and below the model read back (two-sided
//! functional spec, capability 158).
//!
//! The model's file (its Source: path, state, Relink, Update
//! automatically) is slice 14's section, which goes under this one, at
//! the place marked in [`show`].

use dc_app::models::{self, ModelSection, Row};
use dc_app::problems::Problems;
use dc_app::{CommandError, StrKey};
use dc_job::model::ModelEdit;
use dc_project::{InstanceId, MeshUnits, UpAxis};
use eframe::egui::{self, Id, Rect, Stroke, TextStyle, Ui, UiBuilder};

use crate::shell::theme::{self, Palette};
use crate::shell::window::{Action, FrameState};
use crate::widgets::button::{ButtonSpec, Kind, button, text};
use crate::widgets::icon::Icon;
use crate::widgets::segmented::segmented;
use crate::widgets::toggle::toggle;
use crate::widgets::unit_field::{UnitField, field as unit_field, refused_id, row};

/// The lock's column right of the size fields, px, and its toggle.
const LOCK_COLUMN_PX: f32 = 28.0;
const LOCK_GAP_PX: f32 = 4.0;
const BRACKET_TICK_PX: f32 = 6.0;
/// A quarter-turn button, px wide and high: room for *+90°*.
const TURN_BUTTON_PX: f32 = 40.0;
const TURN_BUTTON_HEIGHT_PX: f32 = 28.0;

/// Where the sizes' lock lives: view state, as the placement fields'
/// proportion link is. Kept for the instance, so another model starts
/// from how it is scaled.
fn lock_id(instance: &InstanceId) -> Id {
    Id::unique(("model_sizes_free", instance.as_str()))
}

/// Whether the sizes of `section`'s model are free of each other: as
/// last set for this instance, else whether the model is not scaled as
/// a whole.
fn sizes_free(ctx: &egui::Context, section: &ModelSection) -> bool {
    free(ctx, &section.instance, section.even)
}

/// Whether the lock of `instance`, whose model is scaled as a whole when
/// `even`, is open.
fn free(ctx: &egui::Context, instance: &InstanceId, even: bool) -> bool {
    ctx.data(|d| d.get_temp::<bool>(lock_id(instance)))
        .unwrap_or(!even)
}

/// `command` with the models' size locks said, when it scales models
/// (functional spec, capability 131): a resize handle's drag and the W
/// and H fields scale a model as a whole while its lock is closed, and
/// in plan only while it is open. Every other command is as it was.
pub(crate) fn sized(
    ctx: &egui::Context,
    app: &dc_app::App,
    command: dc_app::Command,
) -> dc_app::Command {
    let dc_app::Command::TransformInstances { ids, delta } = command else {
        return command;
    };
    let scene = app.scene();
    if !ids.iter().any(|id| scene.model(id).is_some()) {
        return dc_app::Command::TransformInstances { ids, delta };
    }
    let whole = ids
        .iter()
        .filter(|id| {
            scene
                .model(id)
                .is_some_and(|model| !free(ctx, id, model.placement.is_even()))
        })
        .cloned()
        .collect();
    dc_app::Command::TransformSized { ids, delta, whole }
}

/// Pushes what `result` came to: the command, or the refusal for the
/// status bar.
fn push(result: Result<dc_app::Command, CommandError>, out: &mut Vec<Action>) {
    match result {
        Ok(command) => out.push(Action::Run(Box::new(command))),
        Err(CommandError::NothingToDo) => {}
        Err(e) => out.push(Action::Refused(e.to_string())),
    }
}

/// One field's row; the row's vertical middle, and whether its field is
/// narrowed to leave `column_px` free at its right.
fn field_row(
    ui: &mut Ui,
    state: &FrameState<'_>,
    section: &ModelSection,
    shown: &Row,
    column_px: f32,
    out: &mut Vec<Action>,
) -> f32 {
    let strings = state.app.strings();
    let id = Id::unique(("model_field", shown.field.key()));
    // What the field refused of what was typed: kept beside the typed
    // text, as every refused number is (the maintainer's report on
    // phase 7: a refused depth went back to the old value with only the
    // status bar saying why).
    let refused_id = refused_id(id);
    let refused: Option<String> = ui.data(|d| d.get_temp(refused_id));
    let problems = match &refused {
        Some(reason) => Problems::refused(strings, reason).with(shown.problems.clone()),
        None => shown.problems.clone(),
    };
    let (label, output) = row(ui, &shown.label, &shown.help, |ui| {
        if column_px > 0.0 {
            ui.set_max_width((ui.available_width() - column_px).max(0.0));
        }
        unit_field(
            ui,
            UnitField {
                enabled: shown.enabled,
                disabled_reason: (!shown.enabled).then(|| strings.get(StrKey::PlacementLockedNote)),
                problems: Some(&problems),
                ..UnitField::new(id, &shown.label, &shown.text, shown.unit)
            },
        )
    });
    let _ = output.response.labelled_by(label.id);
    if let Some(typed) = output.committed {
        let free = sizes_free(ui.ctx(), section);
        // The command is tried on the project first, so a value it
        // refuses is the field's to say, not only the status bar's.
        let project = state.app.project();
        let result = models::typed(state.app, section, shown.field, &typed, free)
            .and_then(|command| command.apply(project).map(|_| command));
        match result {
            Ok(command) => {
                ui.data_mut(|d| d.remove::<String>(refused_id));
                out.push(Action::Run(Box::new(command)));
            }
            Err(CommandError::NothingToDo) => {
                ui.data_mut(|d| d.remove::<String>(refused_id));
            }
            Err(e) => ui.data_mut(|d| {
                d.insert_temp(refused_id, e.at_field());
            }),
        }
    }
    label.rect.center().y
}

/// The lock right of the size rows: a bracket from the first row's
/// middle to the last's, with a quiet toggle on it holding `lock`
/// (the sizes scale together) or `lock-open` (each is its own).
fn sizes_lock(
    ui: &mut Ui,
    state: &FrameState<'_>,
    section: &ModelSection,
    (top, bottom): (f32, f32),
) {
    let palette = Palette::current(ui);
    let strings = state.app.strings();
    let free = sizes_free(ui.ctx(), section);
    let enabled = !section.locked;
    let x = ui.max_rect().right() - LOCK_COLUMN_PX / 2.0;
    let stroke = Stroke::new(1.0, palette.border_strong);
    let painter = ui.painter();
    for y in [top, bottom] {
        painter.line_segment(
            [egui::pos2(x - BRACKET_TICK_PX, y), egui::pos2(x, y)],
            stroke,
        );
    }
    painter.vline(x, top..=bottom, stroke);
    let toggle = Rect::from_center_size(
        egui::pos2(x, f32::midpoint(top, bottom)),
        egui::vec2(LOCK_COLUMN_PX, LOCK_COLUMN_PX),
    );
    painter.rect_filled(
        toggle.shrink(2.0),
        theme::CONTROL_RADIUS_PX,
        palette.surface_panel,
    );
    let name = strings.get(if section.mesh.is_some() {
        StrKey::ModelLock
    } else {
        StrKey::ModelLockProportions
    });
    let (icon, colour) = match (free, enabled) {
        (true, true) => (Icon::LockOpen, palette.text_secondary),
        (false, true) => (Icon::Lock, palette.text_primary),
        (true, false) => (Icon::LockOpen, palette.text_disabled),
        (false, false) => (Icon::Lock, palette.text_disabled),
    };
    let spec = ButtonSpec::new(Kind::Quiet, "")
        .width(LOCK_COLUMN_PX)
        .height(LOCK_COLUMN_PX)
        .named(name)
        .tooltip(name)
        .pressed(!free)
        .enabled(enabled);
    // A child of its own, placed over the rows: it takes no room.
    let mut over = ui.new_child(UiBuilder::new().max_rect(toggle));
    let clicked = button(&mut over, spec).clicked();
    let glyph = icon.galley(ui, theme::ICON_SMALL_PX, colour);
    ui.painter()
        .galley(toggle.center() - glyph.size() / 2.0, glyph, colour);
    if clicked {
        ui.data_mut(|d| d.insert_temp(lock_id(&section.instance), !free));
    }
}

/// A mesh's turn rows, each with a quarter turn either way, then
/// *Reset*; and how it stands.
fn mesh_rows(ui: &mut Ui, state: &FrameState<'_>, section: &ModelSection, out: &mut Vec<Action>) {
    let Some(mesh) = &section.mesh else {
        return;
    };
    let strings = state.app.strings();
    for (shown, axis) in mesh
        .turn
        .iter()
        .zip([StrKey::ModelAxisX, StrKey::ModelAxisY])
    {
        let column = 2.0 * TURN_BUTTON_PX + LOCK_GAP_PX + 2.0;
        let middle = field_row(ui, state, section, shown, column, out);
        // The two buttons, in the room the field left at its right.
        let right = ui.max_rect().right();
        let slots = Rect::from_center_size(
            egui::pos2(right - TURN_BUTTON_PX - 1.0, middle),
            egui::vec2(2.0 * TURN_BUTTON_PX + 2.0, TURN_BUTTON_HEIGHT_PX),
        );
        let mut over = ui.new_child(
            UiBuilder::new()
                .max_rect(slots)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        over.spacing_mut().item_spacing.x = 2.0;
        for (by_deg, face, name) in [
            (-90.0, StrKey::ModelTurnBackFace, StrKey::ModelTurnBack),
            (90.0, StrKey::ModelTurnOnFace, StrKey::ModelTurnOn),
        ] {
            let name = strings.fmt(name, &[("axis", strings.get(axis))]);
            let spec = ButtonSpec::new(Kind::Quiet, strings.get(face))
                .width(TURN_BUTTON_PX)
                .height(TURN_BUTTON_HEIGHT_PX)
                .named(&name)
                .tooltip(&name);
            if button(&mut over, spec).clicked() {
                push(
                    models::turn_by(state.app, section, shown.field, by_deg),
                    out,
                );
            }
        }
    }
    ui.horizontal(|ui| {
        ui.add_space(crate::widgets::row::FIELD_COLUMN_PX);
        let reset = ButtonSpec::new(Kind::Secondary, strings.get(StrKey::ModelTurnReset))
            .tooltip(strings.get(StrKey::ModelTurnResetHelp))
            .enabled(mesh.turned);
        if button(ui, reset).clicked() {
            out.push(Action::run(models::set(
                section,
                ModelEdit::Turn {
                    x_deg: 0.0,
                    y_deg: 0.0,
                },
            )));
        }
    });
    ui.add_space(4.0);
    // How it was stood when it was added, to choose again.
    let choice =
        |ui: &mut Ui, label: StrKey, help: StrKey, salt: &str, options: &[&str], at: usize| {
            let label_text = strings.get(label);
            let label = crate::widgets::row::inline_label(ui, label_text, strings.get(help));
            let shown = ui.scope(|ui| {
                segmented(
                    ui,
                    Id::unique(("model_choice", salt)),
                    options,
                    at,
                    ui.available_width(),
                )
            });
            let _ =
                crate::widgets::help::control(ui, shown.response, label_text).labelled_by(label.id);
            ui.add_space(4.0);
            shown.inner
        };
    // Five units: a dropdown, as the model sheet's.
    {
        let label_text = strings.get(StrKey::AppModelUnits);
        let label = crate::widgets::row::inline_label(
            ui,
            label_text,
            strings.get(StrKey::AppModelUnitsHelp),
        );
        let mut picked: MeshUnits = mesh.units;
        let dropdown = egui::ComboBox::from_id_salt(("model_choice", "units"))
            .icon(crate::widgets::icon::combo_chevron)
            .width(ui.available_width())
            .selected_text(strings.get(super::model::units_name(mesh.units)))
            .show_ui(ui, |ui| {
                for units in MeshUnits::ALL {
                    ui.selectable_value(
                        &mut picked,
                        units,
                        strings.get(super::model::units_name(units)),
                    );
                }
            })
            .response;
        let _ = crate::widgets::help::control(ui, dropdown, label_text).labelled_by(label.id);
        ui.add_space(4.0);
        if picked != mesh.units {
            out.push(Action::run(models::set(section, ModelEdit::Units(picked))));
        }
    }
    const AXES: [UpAxis; 3] = [UpAxis::Z, UpAxis::Y, UpAxis::X];
    let axes = [
        strings.get(StrKey::AppModelUpZ),
        strings.get(StrKey::AppModelUpY),
        strings.get(StrKey::AppModelUpX),
    ];
    let at = AXES.iter().position(|a| *a == mesh.up).unwrap_or(0);
    if let Some(up) = choice(
        ui,
        StrKey::AppModelUp,
        StrKey::AppModelUpHelp,
        "up",
        &axes,
        at,
    )
    .and_then(|chosen| AXES.get(chosen))
    {
        out.push(Action::run(models::set(section, ModelEdit::Up(*up))));
    }
    let flip = strings.get(StrKey::AppModelFlip);
    let (label, switch) = row(ui, flip, strings.get(StrKey::AppModelFlipHelp), |ui| {
        toggle(ui, mesh.flipped, flip)
    });
    if switch.labelled_by(label.id).clicked() {
        out.push(Action::run(models::set(
            section,
            ModelEdit::Flipped(!mesh.flipped),
        )));
    }
}

/// A heightmap's rows: its Depth and *Invert*, its curve and its
/// smoothing, and what its values were in a 32-bit file.
fn heightmap_rows(
    ui: &mut Ui,
    state: &FrameState<'_>,
    section: &ModelSection,
    out: &mut Vec<Action>,
) {
    let Some(heightmap) = &section.heightmap else {
        return;
    };
    let strings = state.app.strings();
    field_row(ui, state, section, &heightmap.depth, 0.0, out);
    let invert = strings.get(StrKey::AppModelInvert);
    let (label, switch) = row(ui, invert, strings.get(StrKey::AppModelInvertHelp), |ui| {
        toggle(ui, heightmap.inverted, invert)
    });
    if switch.labelled_by(label.id).clicked() {
        out.push(Action::run(models::set(section, ModelEdit::Invert)));
    }
    ui.add_space(4.0);
    field_row(ui, state, section, &heightmap.curve, 0.0, out);
    field_row(ui, state, section, &heightmap.smoothing, 0.0, out);
    if let Some(values) = &heightmap.values {
        crate::widgets::row::hint(ui, values);
    }
}

/// A contour heightmap's rows (contour heightmap addendum, capability
/// 180): its Depth, then the rows the model sheet shows too, each change
/// one `SetModel`, tried on the project first so a refusal stays at its
/// field.
fn contour_rows(
    ui: &mut Ui,
    state: &FrameState<'_>,
    section: &ModelSection,
    out: &mut Vec<Action>,
) {
    use super::contour::{Asked, refuse};
    let Some(rows) = &section.contour else {
        return;
    };
    field_row(ui, state, section, &rows.depth, 0.0, out);
    let strings = state.app.strings();
    let project = state.app.project();
    let display = project.display_units;
    let salt = section.instance.as_str();
    let unit = dc_app::units::suffix(display);
    for asked in super::contour::show(ui, strings, salt, &rows.shown, unit) {
        let command = match &asked {
            Asked::Invert => Ok(models::set(section, ModelEdit::Invert)),
            Asked::Change(change) => Ok(models::contour_change(section, change.clone())),
            Asked::Margin(typed) => {
                models::typed(state.app, section, models::ModelField::Margin, typed, false)
            }
            Asked::BelowTop(key, typed) => {
                dc_app::models::contour::below_top(key.as_deref(), typed, display)
                    .map(|change| models::contour_change(section, change))
            }
        };
        match command.and_then(|command| command.apply(project).map(|_| command)) {
            Ok(command) => {
                refuse(ui.ctx(), salt, &asked, None);
                out.push(Action::Run(Box::new(command)));
            }
            Err(CommandError::NothingToDo) => refuse(ui.ctx(), salt, &asked, None),
            Err(e) => {
                if asked.field(salt).is_some() {
                    refuse(ui.ctx(), salt, &asked, Some(e.at_field()));
                } else {
                    out.push(Action::Refused(e.to_string()));
                }
            }
        }
    }
}

/// *Centre in thickness*, in a two-sided project (two-sided functional
/// spec, capability 158): the button under Top, and under it the stock
/// left above the model and below it. A refusal is said in the status
/// bar, as a typed field's is.
fn centre(ui: &mut Ui, section: &ModelSection, out: &mut Vec<Action>) {
    let Some(row) = &section.centre else {
        return;
    };
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(crate::widgets::row::FIELD_COLUMN_PX);
        let centre = ButtonSpec::new(Kind::Secondary, &row.label)
            .tooltip(&row.help)
            .enabled(row.enabled);
        if button(ui, centre).clicked() {
            out.push(Action::run(models::centre(section)));
        }
    });
    crate::widgets::row::hint(ui, &row.read_back);
}

/// The model's **Source** (capabilities 136, 137 and 139): the path as
/// the project records it; how the file stands against the model;
/// **Update** while it has changed; *Show in folder* and *Open*, for a
/// file that is there at a path that is followed, and for nothing else;
/// *Relink…*; *Update from file…* for a model whose path is not
/// followed; and the *Update automatically* switch.
fn source(ui: &mut Ui, state: &FrameState<'_>, section: &ModelSection, out: &mut Vec<Action>) {
    use crate::shell::links::Request;
    use dc_app::models::SourceShown;
    let palette = Palette::current(ui);
    let strings = state.app.strings();
    let shown = &section.source;
    ui.add_space(8.0);
    let heading = strings.get(StrKey::ModelSource);
    let label = crate::widgets::row::inline_label(
        ui,
        heading,
        strings.get(if shown.shown == SourceShown::None {
            StrKey::ModelSourceNoneHelp
        } else {
            StrKey::ModelSourceHelp
        }),
    );
    let _ = label;
    crate::widgets::row::path(ui, &shown.path);
    if !shown.state.is_empty() {
        let (icon, colours) = match shown.shown {
            SourceShown::Changed => (Icon::Info, palette.status_info),
            SourceShown::NotFollowed | SourceShown::Unreadable | SourceShown::Missing => {
                (Icon::TriangleAlert, palette.status_warning)
            }
            SourceShown::Same | SourceShown::None => (Icon::Check, palette.status_success),
        };
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(theme::ICON_SMALL_PX, theme::ICON_SMALL_PX),
                egui::Sense::hover(),
            );
            let galley = icon.galley(ui, theme::ICON_SMALL_PX, colours.text);
            ui.painter()
                .galley(rect.center() - galley.size() / 2.0, galley, colours.text);
            let state = ui.add(
                egui::Label::new(
                    egui::RichText::new(&shown.state)
                        .text_style(TextStyle::Small)
                        .color(palette.text_primary),
                )
                .wrap()
                .selectable(false),
            );
            // Validation's own words for a path that is never followed
            // are the Warnings drawer's; here they are the hover.
            if !shown.problems.is_empty() {
                let _ = state.on_hover_text(shown.problems.text());
            }
        });
    }
    ui.add_space(4.0);
    let model = &section.model;
    let width = ((ui.available_width() - crate::widgets::row::GAP_PX) / 2.0).max(0.0);
    let pair = |ui: &mut Ui,
                buttons: [(StrKey, StrKey, bool, Kind, Request); 2],
                out: &mut Vec<Action>| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = crate::widgets::row::GAP_PX;
            for (label, help, enabled, kind, request) in buttons {
                let spec = ButtonSpec::new(kind, strings.get(label))
                    .tooltip(strings.get(help))
                    .width(width)
                    .enabled(enabled);
                if button(ui, spec).clicked() {
                    out.push(Action::Links(request));
                }
            }
        });
        ui.add_space(4.0);
    };
    // Why a file cannot be shown or opened is the button's tooltip.
    let absent = match shown.shown {
        SourceShown::NotFollowed => StrKey::ModelNotFollowedHelp,
        _ => StrKey::ModelNoFileHelp,
    };
    if shown.shown != SourceShown::None {
        let help = |there: StrKey| if shown.on_disk { there } else { absent };
        pair(
            ui,
            [
                (
                    StrKey::ModelShowInFolder,
                    help(StrKey::ModelShowInFolderHelp),
                    shown.on_disk,
                    Kind::Secondary,
                    Request::Show(model.clone()),
                ),
                // Only a model file that was read is handed to the
                // system to open: it runs a file that is a program.
                (
                    StrKey::ModelOpen,
                    if shown.can_open {
                        StrKey::ModelOpenHelp
                    } else if shown.on_disk {
                        StrKey::ModelOpenRefusedHelp
                    } else {
                        absent
                    },
                    shown.can_open,
                    Kind::Secondary,
                    Request::Open(model.clone()),
                ),
            ],
            out,
        );
    }
    // The second pair: Relink…, and beside it what takes the file.
    let followed = !matches!(shown.shown, SourceShown::NotFollowed | SourceShown::None);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = crate::widgets::row::GAP_PX;
        let relink = ButtonSpec::new(Kind::Secondary, strings.get(StrKey::ModelRelink))
            .tooltip(strings.get(StrKey::ModelRelinkHelp))
            .width(width);
        if button(ui, relink).clicked() {
            out.push(Action::Links(Request::Relink(model.clone())));
        }
        if shown.shown == SourceShown::Changed {
            let update = ButtonSpec::new(Kind::Primary, strings.get(StrKey::LinksUpdate))
                .tooltip(strings.get(StrKey::LinksUpdateHelp))
                .width(width);
            if button(ui, update).clicked() {
                out.push(Action::Links(Request::Update(shown.path.clone())));
            }
        } else if shown.shown == SourceShown::NotFollowed {
            let from = ButtonSpec::new(Kind::Secondary, strings.get(StrKey::ModelUpdateFrom))
                .tooltip(strings.get(StrKey::ModelUpdateFromHelp))
                .width(width);
            if button(ui, from).clicked() {
                out.push(Action::Links(Request::UpdateFrom(model.clone())));
            }
        }
    });
    ui.add_space(4.0);
    if shown.shown != SourceShown::None {
        let follow = strings.get(StrKey::ModelFollow);
        let help = strings.get(if followed {
            StrKey::ModelFollowHelp
        } else {
            StrKey::ModelFollowOffHelp
        });
        ui.add_enabled_ui(followed, |ui| {
            let (label, switch) = row(ui, follow, help, |ui| {
                toggle(ui, shown.follow && followed, follow)
            });
            if switch.labelled_by(label.id).clicked() {
                out.push(Action::run(models::set(
                    section,
                    ModelEdit::Follow(!shown.follow),
                )));
            }
        });
    }
}

/// The Model section of the one selected instance `id`: nothing for an
/// instance that places no model.
pub(crate) fn show(ui: &mut Ui, state: &FrameState<'_>, id: &InstanceId, out: &mut Vec<Action>) {
    let Some(section) = models::section(state.app, id) else {
        return;
    };
    let palette = Palette::current(ui);
    text(
        ui,
        &section.title,
        TextStyle::Name(theme::TITLE.into()),
        palette.text_primary,
    );
    ui.add_space(4.0);
    // The sizes, and the lock at their right.
    let mut middles = Vec::with_capacity(section.sizes.len());
    for shown in &section.sizes {
        middles.push(field_row(
            ui,
            state,
            &section,
            shown,
            LOCK_GAP_PX + LOCK_COLUMN_PX,
            out,
        ));
    }
    if let (Some(first), Some(last)) = (middles.first(), middles.last()) {
        sizes_lock(ui, state, &section, (*first, *last));
    }
    // Top, and Bottom read back under it.
    field_row(ui, state, &section, &section.top, 0.0, out);
    if section.bottom_problems.is_empty() {
        crate::widgets::row::hint(ui, &section.bottom);
    } else {
        // Below the stock: what is down there is not cut.
        crate::widgets::row::derived(ui, true, &section.bottom);
        crate::widgets::row::line(ui, true, &section.bottom_problems.text());
    }
    centre(ui, &section, out);
    ui.add_space(4.0);
    mesh_rows(ui, state, &section, out);
    heightmap_rows(ui, state, &section, out);
    contour_rows(ui, state, &section, out);
    // A two-sided project's tabs on the model (capability 163).
    super::model_tabs::show(ui, state, id, out);
    source(ui, state, &section, out);
    ui.add_space(8.0);
    let (rule, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(
        rule.x_range(),
        rule.center().y,
        Stroke::new(1.0, palette.border_default),
    );
    ui.add_space(8.0);
}
