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

/// A flip option's height, px: its diagram over its name.
const FLIP_PX: f32 = 64.0;
/// The diagram's stock, px.
const DIAGRAM_PX: egui::Vec2 = egui::vec2(40.0, 26.0);

/// **Turned over**: *Left to right* and *Front to back* across
/// `width_px`, each with a small diagram of the stock and its flip line,
/// `flip` chosen. The flip picked this frame, if the other.
pub(crate) fn flip_choice(
    ui: &mut Ui,
    strings: &Strings,
    flip: Flip,
    width_px: f32,
) -> Option<Flip> {
    const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];
    let palette = Palette::current(ui);
    let gap = theme::GAP_PX;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width_px, FLIP_PX), Sense::hover());
    let cell_px = (rect.width() - gap) / 2.0;
    let enabled = ui.is_enabled();
    let mut picked = None;
    for (n, option) in FLIPS.into_iter().enumerate() {
        #[allow(clippy::cast_precision_loss, reason = "0 or 1")]
        let left = rect.left() + n as f32 * (cell_px + gap);
        let cell = Rect::from_min_size(egui::pos2(left, rect.top()), egui::vec2(cell_px, FLIP_PX));
        let name = dc_app::sides::flip_label(strings, option);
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
            egui::pos2(cell.center().x, cell.top() + 8.0 + DIAGRAM_PX.y / 2.0),
            DIAGRAM_PX,
        );
        diagram(painter, stock, option, palette, text);
        let style = if chosen {
            TextStyle::Name(theme::MEDIUM_STYLE.into())
        } else {
            TextStyle::Body
        };
        painter.text(
            egui::pos2(cell.center().x, cell.bottom() - 13.0),
            egui::Align2::CENTER_CENTER,
            name,
            style.resolve(ui.style()),
            if enabled { text } else { palette.text_disabled },
        );
        focus_ring_at(ui, &response, theme::CONTROL_RADIUS_PX);
    }
    picked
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
