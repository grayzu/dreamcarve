// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The side switch and the flip's two diagrams
//! (`docs/specs/phase-7/two-sided-design.md`, "Visual design"; two-sided
//! functional spec, capabilities 155 and 156). The switch is one widget,
//! a two-way control *Top* and *Bottom*, shown only in a two-sided
//! project, wherever operations are shown: every one of them reads and
//! sets `dc_app::App::face`. The flip's choice is two options, each a
//! small diagram of the stock with its flip line over its name.

use dc_app::{StrKey, Strings};
use dc_project::{Face, Flip};
use eframe::egui::{self, Id, Rect, Sense, Stroke, StrokeKind, TextStyle, Ui};

use crate::shell::theme::{self, Palette};
use crate::widgets::button::focus_ring_at;
use crate::widgets::segmented::segmented_sized;

/// The switch's width, px: *Top* and *Bottom* with room to spare.
pub(crate) const SWITCH_PX: f32 = 132.0;
/// The switch's height in a step's header, px: under the title's line.
pub(crate) const HEADER_SWITCH_PX: f32 = 26.0;

/// The side switch at `size`, `face` chosen: the side picked this frame,
/// if the other. `salt` tells the places it is shown apart.
pub(crate) fn side_switch(
    ui: &mut Ui,
    salt: &str,
    strings: &Strings,
    face: Face,
    size: egui::Vec2,
) -> Option<Face> {
    const FACES: [Face; 2] = [Face::Top, Face::Bottom];
    let labels = FACES.map(|face| dc_app::sides::face_text(strings, face));
    let selected = usize::from(face == Face::Bottom);
    let shown = ui.scope(|ui| {
        segmented_sized(
            ui,
            Id::unique(("dc.side_switch", salt)),
            &labels,
            selected,
            size,
        )
    });
    let _ = shown
        .response
        .on_hover_text(strings.get(StrKey::OperationsSideHelp));
    shown.inner.and_then(|n| FACES.get(n).copied())
}

/// A flip option's least height, px: its diagram over its name on one
/// line.
const FLIP_PX: f32 = 64.0;
/// The diagram's stock, px.
const DIAGRAM_PX: egui::Vec2 = egui::vec2(40.0, 26.0);
/// The least room between a flip's name and its card's border, px.
const NAME_PAD_PX: f32 = 4.0;
/// Above the diagram, between it and the name, and under the name, px.
const DIAGRAM_TOP_PX: f32 = 8.0;
const NAME_GAP_PX: f32 = 9.0;
const NAME_FOOT_PX: f32 = 5.0;

/// **Turned over**: *Left to right* and *Front to back* across
/// `width_px`, each with a small diagram of the stock and its flip line,
/// `flip` chosen. The flip picked this frame, if the other. A name wider
/// than its card is set on two lines and both cards grow to hold it.
pub(crate) fn flip_choice(
    ui: &mut Ui,
    strings: &Strings,
    flip: Flip,
    width_px: f32,
) -> Option<Flip> {
    const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];
    let palette = Palette::current(ui);
    let gap = theme::GAP_PX;
    let cell_px = (width_px - gap) / 2.0;
    let room_px = cell_px - 2.0 * NAME_PAD_PX;
    let enabled = ui.is_enabled();
    let names = FLIPS.map(|option| {
        let style = if option == flip {
            TextStyle::Name(theme::MEDIUM_STYLE.into())
        } else {
            TextStyle::Body
        };
        let name = dc_app::sides::flip_label(strings, option);
        (
            name,
            name_lines(ui, name, &style.resolve(ui.style()), room_px),
        )
    });
    let text_px = names
        .iter()
        .map(|(_, lines)| lines.iter().map(|l| l.size().y).sum::<f32>())
        .fold(0.0, f32::max);
    // The diagram and its margins over the name, a margin under it.
    let height_px =
        (DIAGRAM_TOP_PX + DIAGRAM_PX.y + NAME_GAP_PX + text_px + NAME_FOOT_PX).max(FLIP_PX);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width_px, height_px), Sense::hover());
    let mut picked = None;
    for (n, (option, (name, lines))) in FLIPS.into_iter().zip(names).enumerate() {
        #[allow(clippy::cast_precision_loss, reason = "0 or 1")]
        let left = rect.left() + n as f32 * (cell_px + gap);
        let cell =
            Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(cell_px, height_px));
        let response = ui.interact(cell, Id::unique(("dc.project.flip", n)), Sense::click());
        let chosen = option == flip;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, chosen, name)
        });
        if response.clicked() && !chosen {
            picked = Some(option);
        }
        let painter = ui.painter();
        let (fill, border, text) = if chosen {
            (
                palette.surface_raised,
                Stroke::new(1.5, palette.accent),
                palette.text_primary,
            )
        } else if response.hovered() {
            (
                palette.surface_hover,
                Stroke::new(1.0, palette.border_default),
                palette.text_secondary,
            )
        } else {
            (
                palette.surface_sunken,
                Stroke::new(1.0, palette.border_default),
                palette.text_secondary,
            )
        };
        painter.rect(
            cell,
            theme::CONTROL_RADIUS_PX,
            fill,
            border,
            StrokeKind::Inside,
        );
        let stock = Rect::from_center_size(
            egui::pos2(
                cell.center().x,
                cell.top() + DIAGRAM_TOP_PX + DIAGRAM_PX.y / 2.0,
            ),
            DIAGRAM_PX,
        );
        diagram(painter, stock, option, palette, text);
        // The name's lines, each centred, under the diagram.
        let ink = if enabled { text } else { palette.text_disabled };
        let mut y = stock.bottom() + NAME_GAP_PX;
        for line in lines {
            let size = line.size();
            painter.galley_with_override_text_color(
                egui::pos2(cell.center().x - size.x / 2.0, y),
                line,
                ink,
            );
            y += size.y;
        }
        focus_ring_at(ui, &response, theme::CONTROL_RADIUS_PX);
    }
    picked
}

/// `name` in `font` as lines no wider than `room_px` where its words
/// allow: whole when it fits, else a word at a time. The painter gives
/// them the card's ink.
fn name_lines(
    ui: &Ui,
    name: &str,
    font: &egui::FontId,
    room_px: f32,
) -> Vec<std::sync::Arc<egui::Galley>> {
    let lay = |text: String| {
        ui.painter()
            .layout_no_wrap(text, font.clone(), ui.visuals().text_color())
    };
    let whole = lay(name.to_owned());
    if whole.size().x <= room_px {
        return vec![whole];
    }
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in name.split(' ') {
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && lay(longer.clone()).size().x > room_px {
            lines.push(lay(std::mem::take(&mut line)));
            line = word.to_owned();
        } else {
            line = longer;
        }
    }
    if !line.is_empty() {
        lines.push(lay(line));
    }
    lines
}

/// The stock in plan with the line it is turned about, dashed, and an
/// arrow across the line each way: left and right change places, or
/// front and back.
fn diagram(
    painter: &egui::Painter,
    stock: Rect,
    flip: Flip,
    palette: &Palette,
    ink: egui::Color32,
) {
    painter.rect_stroke(stock, 2.0, Stroke::new(1.25, ink), StrokeKind::Inside);
    let line = Stroke::new(1.25, palette.viewport_flip_line);
    let (from, to, along) = match flip {
        Flip::LeftToRight => (
            egui::pos2(stock.center().x, stock.top() - 4.0),
            egui::pos2(stock.center().x, stock.bottom() + 4.0),
            egui::vec2(1.0, 0.0),
        ),
        Flip::FrontToBack => (
            egui::pos2(stock.left() - 4.0, stock.center().y),
            egui::pos2(stock.right() + 4.0, stock.center().y),
            egui::vec2(0.0, 1.0),
        ),
    };
    painter.extend(egui::Shape::dashed_line(&[from, to], line, 3.0, 2.0));
    // The arrow across the line, a head at each end.
    let reach = match flip {
        Flip::LeftToRight => stock.width() / 2.0 - 5.0,
        Flip::FrontToBack => stock.height() / 2.0 - 4.0,
    };
    let centre = stock.center();
    let (a, b) = (centre - along * reach, centre + along * reach);
    let arrow = Stroke::new(1.25, ink);
    painter.line_segment([a, b], arrow);
    let across = egui::vec2(-along.y, along.x);
    for (tip, back) in [(a, along), (b, -along)] {
        painter.line_segment([tip, tip + back * 3.5 + across * 2.5], arrow);
        painter.line_segment([tip, tip + back * 3.5 - across * 2.5], arrow);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;

    use super::*;

    /// The control column of the Stock step at the panel's least width,
    /// px, where the Turned over row has its two cards.
    const WIDTH_PX: f32 = 160.0;

    /// Both flips' names in English.
    fn strings() -> Strings {
        Strings::english()
    }

    /// The two cards in `width_px`, once the app's styles are applied.
    fn cards(ui: &mut Ui, width_px: f32) {
        let styled = ui
            .style()
            .text_styles
            .contains_key(&TextStyle::Name(theme::MEDIUM_STYLE.into()));
        if !styled {
            theme::apply(ui.ctx(), dc_app::Theme::Dark);
            ui.ctx().request_repaint();
            return;
        }
        let _ = flip_choice(ui, &strings(), Flip::LeftToRight, width_px);
    }

    /// Each flip's name is drawn whole inside its own card, with room to
    /// its border, at the Stock step's column width and wider: *Front to
    /// back* in a 76-px card was drawn over the card's right edge
    /// (sub-phase 7.7's review pictures, `j1` and `j2`). Where it does
    /// not fit on one line it is on two, and the cards are taller.
    #[test]
    fn each_name_is_inside_its_card() {
        for width_px in [WIDTH_PX, 200.0, 296.0] {
            let mut h = Harness::new_ui(move |ui| cards(ui, width_px));
            h.run();
            let cells: Vec<(String, Rect)> = ["Left to right", "Front to back"]
                .into_iter()
                .map(|name| {
                    (
                        name.to_owned(),
                        h.get_by_role_and_label(Role::RadioButton, name).rect(),
                    )
                })
                .collect();
            let texts: Vec<(String, Rect)> = h
                .output()
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    // The whole galley, not what a clip leaves of it: a
                    // name cut at the border is no better than one over it.
                    egui::Shape::Text(text) => Some((
                        text.galley.text().to_owned(),
                        Rect::from_min_size(text.pos, text.galley.size()),
                    )),
                    _ => None,
                })
                .collect();
            for (name, cell) in &cells {
                // The lines drawn in the card, top to bottom, are its
                // name, and each is inside it.
                let mut lines: Vec<&(String, Rect)> = texts
                    .iter()
                    .filter(|(_, drawn)| cell.contains(drawn.center()))
                    .collect();
                lines.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
                let said: Vec<&str> = lines.iter().map(|(text, _)| text.as_str()).collect();
                assert_eq!(said.join(" "), *name, "{width_px}: {texts:?}");
                for (text, drawn) in lines {
                    assert!(
                        drawn.left() >= cell.left() + 2.0
                            && drawn.right() <= cell.right() - 2.0
                            && drawn.bottom() <= cell.bottom(),
                        "{width_px}: {text} is drawn at {drawn:?}, past its card {cell:?}"
                    );
                }
            }
        }
    }
}
