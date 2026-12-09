// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's **Tabs** in its Properties, in a project cut from two sides
//! (two-sided functional spec, capability 163; the maintainer's report
//! of 2026-12-09): the heading with its help, how many tabs the model
//! has, **Place tabs**, which selects the model and arms the Tab tool,
//! **Count** with **Add evenly** beside it, and **Clear tabs**. What it
//! shows and the command each button makes are `dc_app::model_tabs`'.
//!
//! The count is the panel's own, not the project's: it is kept for the
//! instance while the window is open, and starts at
//! [`dc_app::model_tabs::EVENLY_COUNT`]. What is wrong with it (not a
//! whole number, or more tabs than the outline has room for) is said at
//! the field as the user types it, and *Add evenly* is off with the same
//! words, so nothing is refused after the press (inline validation).

use dc_app::model_tabs::{self, EVENLY_COUNT, TabsGroup};
use dc_app::problems::Problems;
use dc_app::{CommandError, StrKey};
use dc_project::InstanceId;
use eframe::egui::{Id, Ui};

use crate::shell::window::{Action, FrameState};
use crate::widgets::button::{ButtonSpec, Kind, button};
use crate::widgets::unit_field::{UnitField, field as unit_field, row};

/// Where the count typed for `instance` is kept between frames.
fn count_id(instance: &InstanceId) -> Id {
    Id::unique(("dc.model_tabs.count", instance.as_str()))
}

/// The Tabs group of the one selected instance `id`: nothing in a
/// one-sided project, or for an instance that places no mesh.
pub(crate) fn show(ui: &mut Ui, state: &FrameState<'_>, id: &InstanceId, out: &mut Vec<Action>) {
    let Some(group) = model_tabs::group(state.app, id) else {
        return;
    };
    let strings = state.app.strings();
    let project = state.app.project();
    ui.add_space(8.0);
    let _ = crate::widgets::row::inline_label(ui, &group.heading, &group.help);
    crate::widgets::row::hint(ui, &group.count);
    ui.add_space(4.0);
    let width = ((ui.available_width() - crate::widgets::row::GAP_PX) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = crate::widgets::row::GAP_PX;
        let place = ButtonSpec::new(Kind::Secondary, &group.place.0)
            .tooltip(&group.place.1)
            .width(width);
        if button(ui, place).clicked() {
            out.push(Action::PlaceModelTabs(group.instance.clone()));
        }
        let cleared = model_tabs::clear(project, &group.instance);
        let clear = ButtonSpec::new(Kind::Secondary, &group.clear.0)
            .tooltip(if cleared.is_ok() {
                &group.clear.1
            } else {
                strings.get(StrKey::ModelTabsClearNone)
            })
            .width(width)
            .enabled(cleared.is_ok());
        if button(ui, clear).clicked()
            && let Ok(command) = cleared
        {
            out.push(Action::run(command));
        }
    });
    ui.add_space(4.0);
    evenly(ui, state, &group, out);
}

/// **Count** and **Add evenly** beside it: the count typed is kept for
/// the instance, and what is wrong with it said at the field.
fn evenly(ui: &mut Ui, state: &FrameState<'_>, group: &TabsGroup, out: &mut Vec<Action>) {
    let strings = state.app.strings();
    let project = state.app.project();
    let id = count_id(&group.instance);
    let count = ui
        .ctx()
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| EVENLY_COUNT.to_string());
    let made = model_tabs::evenly(project, &group.instance, &count);
    // The tabs there already are no problem: the button is off.
    let problem = match &made {
        Err(CommandError::NothingToDo) | Ok(_) => None,
        Err(e) => Some(e.to_string()),
    };
    let problems = problem
        .as_deref()
        .map_or_else(Problems::none, |reason| Problems::refused(strings, reason));
    let button_px = 112.0_f32;
    let (label, output) = row(ui, &group.count_field.0, &group.count_field.1, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = crate::widgets::row::GAP_PX;
            let output = ui
                .scope(|ui| {
                    ui.set_max_width(
                        (ui.available_width() - button_px - crate::widgets::row::GAP_PX).max(0.0),
                    );
                    unit_field(
                        ui,
                        UnitField {
                            problems: Some(&problems),
                            ..UnitField::new(
                                Id::unique(("dc.model_tabs.count_field", group.instance.as_str())),
                                &group.count_field.0,
                                &count,
                                "",
                            )
                        },
                    )
                })
                .inner;
            let tip = problem.as_deref().unwrap_or(&group.evenly.1);
            let add = ButtonSpec::new(Kind::Primary, &group.evenly.0)
                .tooltip(tip)
                .width(button_px)
                .enabled(made.is_ok());
            (output, button(ui, add))
        })
        .inner
    });
    let (field, add) = output;
    let _ = field.response.labelled_by(label.id);
    if let Some(typed) = field.committed {
        let typed = typed.trim().to_owned();
        ui.ctx().data_mut(|d| d.insert_temp(id, typed.clone()));
        // A press of the button that took the focus from the field goes
        // with what was typed.
        if add.clicked()
            && let Ok(command) = model_tabs::evenly(project, &group.instance, &typed)
        {
            out.push(Action::run(command));
        }
        ui.ctx().request_repaint();
    } else if add.clicked()
        && let Ok(command) = made
    {
        out.push(Action::run(command));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_instance_keeps_its_own_count() {
        assert_ne!(
            count_id(&InstanceId::new("i1")),
            count_id(&InstanceId::new("i2"))
        );
    }
}
