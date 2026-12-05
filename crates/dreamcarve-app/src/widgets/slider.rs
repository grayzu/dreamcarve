// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The slider (`docs/specs/phase-6/design.md`, "Visual design", Stock
//! opacity): a whole number in a range, in steps, on a track in the
//! Simulate scrubber's style: a 4-px `border.default` track, `accent` up
//! to the knob, a 6-px `surface.raised` knob ringed in `accent`. egui's
//! own slider is not used: its value is a drag field and its handle a
//! rectangle. A click or a drag sets the value; with the keyboard on it,
//! the arrow keys step it; a screen reader reads a slider with its range
//! and its step, and can step it or set it.

use std::ops::RangeInclusive;

use eframe::egui::{self, Id, Key, Rect, Response, Sense, Stroke, Ui, accesskit};

use crate::shell::theme::{self, Palette};
use crate::widgets::button::focus_ring_round;

/// The track's height, px: the scrubber's.
const TRACK_PX: f32 = 4.0;
/// The knob's radius, px: the scrubber's.
const KNOB_PX: f32 = 6.0;

/// Draws a slider `width_px` wide, named `name`, at `value` in `range`
/// in steps of `step`. Its response, for a tooltip and the help line,
/// and the value it was moved to this frame, if any.
pub(crate) fn slider(
    ui: &mut Ui,
    id: Id,
    name: &str,
    value: u32,
    range: &RangeInclusive<u32>,
    step: u32,
    width_px: f32,
) -> (Response, Option<u32>) {
    let palette = Palette::current(ui);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width_px, theme::CONTROL_PX), Sense::hover());
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let enabled = ui.is_enabled();
    let (least, most) = (*range.start(), *range.end());
    let now = value.clamp(least, most);
    let track = Rect::from_center_size(
        rect.center(),
        egui::vec2((rect.width() - 2.0 * KNOB_PX).max(0.0), TRACK_PX),
    );

    let mut moved = None;
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if (response.clicked() || response.dragged())
        && let Some(at) = response.interact_pointer_pos()
    {
        let fraction = (at.x - track.left()) / track.width().max(1.0);
        moved = Some(value_at(fraction, range, step));
    }
    let mut steps = 0_i64;
    if response.has_focus() {
        // The arrows step the slider and do not move the keyboard on.
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
        ui.input(|input| {
            steps += presses(input.num_presses(Key::ArrowRight))
                + presses(input.num_presses(Key::ArrowUp))
                - presses(input.num_presses(Key::ArrowLeft))
                - presses(input.num_presses(Key::ArrowDown));
        });
    }
    ui.input(|input| {
        steps +=
            presses(input.num_accesskit_action_requests(response.id, accesskit::Action::Increment))
                - presses(
                    input.num_accesskit_action_requests(response.id, accesskit::Action::Decrement),
                );
    });
    if steps != 0 {
        moved = Some(stepped(moved.unwrap_or(now), steps, range, step));
    }
    let asked = ui.input(|input| {
        input
            .accesskit_action_requests(response.id, accesskit::Action::SetValue)
            .filter_map(|request| match request.data {
                Some(accesskit::ActionData::NumericValue(value)) => Some(value),
                _ => None,
            })
            .last()
    });
    if let Some(asked) = asked.filter(|v| v.is_finite()) {
        let held = asked.round().clamp(f64::from(least), f64::from(most));
        // Held to the range just above, so whole and in a `u32`.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "held to the slider's range"
        )]
        let held = held as u32;
        moved = Some(stepped(held, 0, range, step));
    }
    let moved = moved.filter(|v| *v != value);
    let shown = moved.unwrap_or(now);

    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Slider, enabled, name);
        info.value = Some(f64::from(shown));
        info
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_min_numeric_value(f64::from(least));
        node.set_max_numeric_value(f64::from(most));
        node.set_numeric_value_step(f64::from(step.max(1)));
        node.add_action(accesskit::Action::SetValue);
        if shown < most {
            node.add_action(accesskit::Action::Increment);
        }
        if shown > least {
            node.add_action(accesskit::Action::Decrement);
        }
    });

    let (fill, ring) = if enabled {
        (palette.accent, palette.accent)
    } else {
        (palette.text_disabled, palette.text_disabled)
    };
    let x = track.left() + track.width() * fraction_of(shown, range);
    let painter = ui.painter();
    painter.rect_filled(track, TRACK_PX / 2.0, palette.border_default);
    painter.rect_filled(
        Rect::from_min_max(track.min, egui::pos2(x, track.max.y)),
        TRACK_PX / 2.0,
        fill,
    );
    painter.circle(
        egui::pos2(x, track.center().y),
        KNOB_PX,
        palette.surface_raised,
        Stroke::new(1.5, ring),
    );
    if enabled && (response.hovered() || response.dragged()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    focus_ring_round(ui, &response, rect, theme::pill(rect.height()));
    (response, moved)
}

/// A count of presses as a signed number of steps.
fn presses(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

/// How far along the track `value` is, 0 to 1.
fn fraction_of(value: u32, range: &RangeInclusive<u32>) -> f32 {
    let (least, most) = (*range.start(), *range.end());
    if most <= least {
        return 0.0;
    }
    // Small whole numbers, exact in an `f32`.
    #[expect(clippy::cast_precision_loss, reason = "a slider's few steps")]
    let fraction = (value.clamp(least, most) - least) as f32 / (most - least) as f32;
    fraction
}

/// The value at `fraction` of the way along the track, held to `range`
/// and to its steps of `step` from the range's start.
fn value_at(fraction: f32, range: &RangeInclusive<u32>, step: u32) -> u32 {
    let (least, most) = (*range.start(), *range.end());
    let step = step.max(1);
    let span = most.saturating_sub(least);
    let along = f64::from(fraction.clamp(0.0, 1.0)) * f64::from(span);
    // Between 0 and the span's steps, so whole and in a `u32`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a count of steps within the range"
    )]
    let index = (along / f64::from(step)).round().max(0.0) as u32;
    least.saturating_add(index.saturating_mul(step)).min(most)
}

/// `value` moved `steps` steps of `step` (back when negative), held to
/// `range` and on its steps: a value off them goes to the next step the
/// way it moves, or to the nearest when it does not move.
fn stepped(value: u32, steps: i64, range: &RangeInclusive<u32>, step: u32) -> u32 {
    let (least, most) = (*range.start(), *range.end());
    let step = step.max(1);
    let from = value.clamp(least, most);
    // The last step is the range's end, on a step or not.
    let last = i64::from((most - least).div_ceil(step));
    let offset = from - least;
    let (below, on_step) = if from == most {
        (last, true)
    } else {
        (i64::from(offset / step), offset % step == 0)
    };
    let index = match (steps.signum(), on_step) {
        (_, true) | (1, false) => below.saturating_add(steps),
        (-1, false) => (below + 1).saturating_add(steps),
        _ => i64::from((offset + step / 2) / step),
    };
    let index = u32::try_from(index.clamp(0, last)).unwrap_or(0);
    least.saturating_add(index.saturating_mul(step)).min(most)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Capability 117a's slider, 10 to 100 % in steps of 5: the track's
    /// ends are the range's ends, a point between takes the nearest step
    /// (its middle is 55 %), the arrow keys move a step and stop at the
    /// ends, and a value off the steps (a hand-edited `gui.toml`) moves
    /// onto them.
    #[test]
    fn a_value_is_held_to_the_range_and_the_step() {
        let range = 10..=100;
        for (fraction, want) in [
            (-0.5, 10),
            (0.0, 10),
            (0.02, 10),
            (0.04, 15),
            (0.5, 55),
            (0.97, 95),
            (0.99, 100),
            (1.0, 100),
            (3.0, 100),
        ] {
            assert_eq!(value_at(fraction, &range, 5), want, "at {fraction}");
        }
        for (value, steps, want) in [
            (100, 1, 100),
            (100, -1, 95),
            (55, -9, 10),
            (55, -10, 10),
            (10, -1, 10),
            (10, 2, 20),
            (57, 1, 60),
            (57, -1, 55),
            (3, 0, 10),
            (250, 0, 100),
        ] {
            assert_eq!(
                stepped(value, steps, &range, 5),
                want,
                "{value} moved {steps}"
            );
        }
    }
}
