// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A contour heightmap's rows, in the model sheet and in Properties
//! alike (contour heightmap addendum, capabilities 172 to 174 and 180):
//! Invert with its caption, *Regions go up* or *Regions go down*; Group
//! by; Band margin; Rest; a summary line; and, folded under
//! *Regions and heights* so the panel stays plain, each region with its
//! swatch, Include, its height below the stock top (typing one turns
//! custom heights on) and a move up or down the stack, the Rest's row,
//! *Reverse order* and *Space evenly*.
//!
//! What is asked comes back as [`Asked`]: the sheet makes it to its
//! draft, Properties runs it as one `SetModel`. A refusal is kept at the
//! field it is about ([`refuse`]) and shown there, as every refused
//! number is.

use dc_app::models::contour::{ContourShown, GROUPS, RESTS, moved};
use dc_app::problems::Problems;
use dc_app::{StrKey, Strings};
use dc_job::model::ContourEdit;
use eframe::egui::{self, Id, Sense, TextStyle, Ui};

use crate::shell::theme::{self, Palette};
use crate::widgets::button::{ButtonSpec, Kind, button};
use crate::widgets::checkbox::checkbox;
use crate::widgets::segmented::segmented;
use crate::widgets::toggle::toggle;
use crate::widgets::unit_field::{UnitField, field as unit_field, refused_id, row};

/// One thing asked of a contour heightmap's rows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Asked {
    /// A change of the model's own settings.
    Change(ContourEdit),
    /// Invert turned over.
    Invert,
    /// The Band margin typed: the text, to read in the project's units.
    Margin(String),
    /// A height typed for a region (its key) or the Rest (`None`).
    BelowTop(Option<String>, String),
}

impl Asked {
    /// The field the refusal of this is shown at.
    pub(crate) fn field(&self, salt: &str) -> Option<Id> {
        match self {
            Self::Margin(_) => Some(field_id(salt, "margin")),
            Self::BelowTop(key, _) => Some(field_id(salt, key.as_deref().unwrap_or("\u{0}rest"))),
            Self::Change(_) | Self::Invert => None,
        }
    }
}

/// The id of the field `key` of the rows drawn under `salt`.
pub(crate) fn field_id(salt: &str, key: &str) -> Id {
    Id::unique(("contour_field", salt, key))
}

/// Keeps `reason` at the field `asked` is about, or forgets the refusal
/// there when `reason` is `None`.
pub(crate) fn refuse(ctx: &egui::Context, salt: &str, asked: &Asked, reason: Option<String>) {
    let Some(id) = asked.field(salt) else {
        return;
    };
    ctx.data_mut(|d| match reason {
        Some(reason) => {
            d.insert_temp(refused_id(id), reason);
        }
        None => d.remove::<String>(refused_id(id)),
    });
}

/// A length field's row, with its refusal and validation's `problems`.
fn length(
    ui: &mut Ui,
    strings: &Strings,
    id: Id,
    (label, help): (&str, &str),
    (text, unit): (&str, &str),
    problems: &Problems,
) -> Option<String> {
    let refused: Option<String> = ui.data(|d| d.get_temp(refused_id(id)));
    let problems = match &refused {
        Some(reason) => Problems::refused(strings, reason).with(problems.clone()),
        None => problems.clone(),
    };
    let (label_response, output) = row(ui, label, help, |ui| {
        unit_field(
            ui,
            UnitField {
                problems: Some(&problems),
                ..UnitField::new(id, label, text, unit)
            },
        )
    });
    let _ = output.response.labelled_by(label_response.id);
    output.committed
}

/// A labelled segmented control; the option clicked, if another.
fn choice(
    ui: &mut Ui,
    salt: &str,
    (label, help): (&str, &str),
    options: &[&str],
    at: usize,
) -> Option<usize> {
    let label_response = crate::widgets::row::inline_label(ui, label, help);
    let picked = ui.scope(|ui| {
        segmented(
            ui,
            Id::unique(("contour_choice", salt, label)),
            options,
            at,
            ui.available_width(),
        )
    });
    let _ = label_response;
    ui.add_space(4.0);
    picked.inner
}

/// Whether the *Regions and heights* section under `salt` is open: view
/// state, closed until it is opened.
fn open_id(salt: &str) -> Id {
    Id::unique(("contour_advanced", salt))
}

/// The rows of `shown`, under `salt` (the sheet's or an instance's),
/// with lengths in `unit`.
pub(crate) fn show(
    ui: &mut Ui,
    strings: &Strings,
    salt: &str,
    shown: &ContourShown,
    unit: &str,
) -> Vec<Asked> {
    let mut asked = Vec::new();
    // Invert, its caption saying what it does.
    let caption = strings.get(if shown.inverted {
        StrKey::ModelContourInvertDown
    } else {
        StrKey::ModelContourInvertUp
    });
    let (label, switch) = row(
        ui,
        strings.get(StrKey::AppModelInvert),
        strings.get(StrKey::ModelContourInvertHelp),
        |ui| {
            ui.horizontal(|ui| {
                let switch = toggle(ui, shown.inverted, strings.get(StrKey::AppModelInvert));
                ui.label(
                    egui::RichText::new(caption)
                        .text_style(TextStyle::Small)
                        .color(Palette::current(ui).text_secondary),
                );
                switch
            })
            .inner
        },
    );
    if switch.labelled_by(label.id).clicked() {
        asked.push(Asked::Invert);
    }
    ui.add_space(4.0);
    let groups: Vec<&str> = GROUPS.iter().map(|(_, key)| strings.get(*key)).collect();
    let at = GROUPS
        .iter()
        .position(|(g, _)| *g == shown.group_by)
        .unwrap_or(0);
    if let Some((group, _)) = choice(
        ui,
        salt,
        (
            strings.get(StrKey::ModelContourGroupBy),
            strings.get(StrKey::ModelContourGroupByHelp),
        ),
        &groups,
        at,
    )
    .and_then(|k| GROUPS.get(k))
    {
        asked.push(Asked::Change(ContourEdit::GroupBy(*group)));
    }
    if let Some(typed) = length(
        ui,
        strings,
        field_id(salt, "margin"),
        (
            strings.get(StrKey::ModelContourMargin),
            strings.get(StrKey::ModelContourMarginHelp),
        ),
        (&shown.margin, unit),
        &Problems::none(),
    ) {
        asked.push(Asked::Margin(typed));
    }
    ui.add_space(4.0);
    let rests: Vec<&str> = RESTS.iter().map(|(_, key)| strings.get(*key)).collect();
    let at = RESTS
        .iter()
        .position(|(r, _)| *r == shown.rest)
        .unwrap_or(0);
    if let Some((rest, _)) = choice(
        ui,
        salt,
        (
            strings.get(StrKey::ModelContourRest),
            strings.get(StrKey::ModelContourRestHelp),
        ),
        &rests,
        at,
    )
    .and_then(|k| RESTS.get(k))
    {
        asked.push(Asked::Change(ContourEdit::Rest(*rest)));
    }
    crate::widgets::row::hint(ui, &shown.summary);
    if !shown.problems.is_empty() {
        crate::widgets::row::line(ui, true, &shown.problems.text());
    }
    // The regions, folded: the advanced part.
    let open = ui
        .data(|d| d.get_temp::<bool>(open_id(salt)))
        .unwrap_or(false);
    let located = shown
        .regions
        .iter()
        .any(|r| !r.problems.is_empty())
        .then_some((dc_job::Tier::Error, 1));
    let clicked = crate::widgets::section::section(
        ui,
        Id::unique(("contour_section", salt)),
        strings.get(StrKey::ModelContourAdvanced),
        open,
        located,
        |ui| regions(ui, strings, salt, shown, unit, &mut asked),
    );
    if clicked {
        ui.data_mut(|d| d.insert_temp(open_id(salt), !open));
    }
    asked
}

/// The regions, bottom first, the Rest's row, and the two buttons.
fn regions(
    ui: &mut Ui,
    strings: &Strings,
    salt: &str,
    shown: &ContourShown,
    unit: &str,
    asked: &mut Vec<Asked>,
) {
    let palette = Palette::current(ui);
    crate::widgets::row::hint(ui, strings.get(StrKey::ModelContourAdvancedHelp));
    let below = strings.get(StrKey::ModelContourBelowTop);
    let below_help = strings.get(StrKey::ModelContourBelowTopHelp);
    for region in &shown.regions {
        ui.horizontal(|ui| {
            // The swatch: the region's fill.
            let (swatch, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::hover());
            ui.painter().rect_filled(
                swatch,
                2.0,
                theme::swatch(&region.colour).unwrap_or(palette.text_secondary),
            );
            let mut include = region.include;
            let name = strings.fmt(StrKey::ModelContourInclude, &[("name", &region.name)]);
            let response = checkbox(
                ui,
                ("contour_include", salt, &region.key),
                &mut include,
                &region.name,
            )
            .on_hover_text(&name);
            if response.changed() {
                asked.push(Asked::Change(ContourEdit::Include {
                    key: region.key.clone(),
                    include,
                }));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (up, glyph, key) in [
                    (true, "\u{2191}", StrKey::ModelContourMoveUp),
                    (false, "\u{2193}", StrKey::ModelContourMoveDown),
                ] {
                    let step = moved(shown, &region.key, up);
                    let tip = strings.fmt(key, &[("name", &region.name)]);
                    let spec = ButtonSpec::new(Kind::Quiet, glyph)
                        .width(24.0)
                        .named(&tip)
                        .tooltip(&tip)
                        .enabled(step.is_some());
                    if button(ui, spec).clicked()
                        && let Some(step) = step
                    {
                        asked.push(Asked::Change(step));
                    }
                }
            });
        });
        ui.label(
            egui::RichText::new(&region.facts)
                .text_style(TextStyle::Small)
                .color(palette.text_secondary),
        );
        if region.include
            && let Some(typed) = length(
                ui,
                strings,
                field_id(salt, &region.key),
                (below, below_help),
                (&region.below_top, unit),
                &region.problems,
            )
        {
            asked.push(Asked::BelowTop(Some(region.key.clone()), typed));
        } else if !region.include {
            crate::widgets::row::hint(ui, strings.get(StrKey::ModelContourLeftOut));
        }
        ui.add_space(4.0);
    }
    if let Some(typed) = length(
        ui,
        strings,
        field_id(salt, "\u{0}rest"),
        (strings.get(StrKey::ModelContourRestRow), below_help),
        (&shown.rest_below_top, unit),
        &shown.rest_problems,
    ) {
        asked.push(Asked::BelowTop(None, typed));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = crate::widgets::row::GAP_PX;
        let reverse = ButtonSpec::new(Kind::Secondary, strings.get(StrKey::ModelContourReverse))
            .tooltip(strings.get(StrKey::ModelContourReverseHelp))
            .enabled(shown.regions.len() > 1);
        if button(ui, reverse).clicked() {
            asked.push(Asked::Change(ContourEdit::ReverseOrder));
        }
        let even = ButtonSpec::new(
            Kind::Secondary,
            strings.get(StrKey::ModelContourSpaceEvenly),
        )
        .tooltip(strings.get(StrKey::ModelContourSpaceEvenlyHelp))
        .enabled(shown.custom);
        if button(ui, even).clicked() {
            asked.push(Asked::Change(ContourEdit::SpaceEvenly));
        }
    });
    let _ = theme::CONTROL_PX;
}
