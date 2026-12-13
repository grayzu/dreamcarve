// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the panels show this frame of what a Surface Rough could not
//! reach (`docs/specs/phase-7/rest-rough.md`, capabilities 244 to 246):
//! a panel that draws a read-out or a share asks for it here, and the
//! shell hands the frame's asks to the app once the panels are drawn
//! ([`dc_app::App::want_reach`]), so what nothing shows any more is
//! stopped.

use dc_app::reach::Ask;
use eframe::egui::{self, Id};

/// Where the frame's asks are kept.
fn asks_id() -> Id {
    Id::unique("dc.reach.asks")
}

/// Asks for `ask` this frame.
pub(crate) fn ask(ctx: &egui::Context, ask: Ask) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<Ask>>(asks_id()).push(ask);
    });
}

/// The frame's asks, taken.
pub(crate) fn take(ctx: &egui::Context) -> Vec<Ask> {
    ctx.data_mut(|d| d.remove_temp::<Vec<Ask>>(asks_id()))
        .unwrap_or_default()
}
