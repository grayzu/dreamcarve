// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The 3D view and the side switch on the Simulate step of a two-sided
//! project (the maintainer's decisions of 2026-12-07 on slice 32;
//! `docs/specs/phase-7/two-sided-design.md`, "Visual design →
//! Simulate", and open question 10).
//!
//! - **Bottom on the switch takes the view under the stock**: the
//!   **Bottom** preset, framed, the view it had kept. **Top** puts that
//!   view back; with none kept, a view from below becomes the **Top**
//!   preset, and a view from above is left as it is.
//! - **The playback crossing the turn does what the switch does**, but
//!   never against a view the user chose by hand: once the view is
//!   turned, slid or zoomed, or a preset or a frame is asked for, the
//!   playback moves it no more until the switch is pressed. Play does
//!   not hand it back: the playback stops at the turn and goes on with
//!   Play, so a view chosen while the top side played would be taken
//!   away the moment it mattered.
//!
//! A view already from below is not moved by Bottom, so a view the
//! user turned under the stock by hand is theirs to keep.

use dc_project::{Face, Flip};

use super::camera::{Box3, OrbitCamera, View3};

/// What the side switch and the playback have done to the 3D view, to
/// undo it and to know when not to.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SideView {
    /// The view as it was before the switch or the playback took it
    /// under the stock, to put back on the top side.
    before: Option<OrbitCamera>,
    /// Whether the user has moved the view since the switch was last
    /// pressed.
    by_hand: bool,
}

impl SideView {
    /// The user moved the view: turned, slid or zoomed it, or asked for
    /// a preset or a frame.
    pub const fn moved_by_hand(&mut self) {
        self.by_hand = true;
    }

    /// Whether the user has moved the view since the switch was last
    /// pressed: the playback then leaves it.
    #[must_use]
    pub const fn is_by_hand(&self) -> bool {
        self.by_hand
    }

    /// The side switch was pressed for `face` in a stock turned over by
    /// `flip`, whose box is `bounds`.
    pub fn pressed(&mut self, camera: &mut OrbitCamera, face: Face, flip: Flip, bounds: Box3) {
        self.turn(camera, face, flip, bounds);
        self.by_hand = false;
    }

    /// The playback went into `face`'s part of the job: as
    /// [`SideView::pressed`], unless the user has moved the view since
    /// the switch was last pressed.
    pub fn followed(&mut self, camera: &mut OrbitCamera, face: Face, flip: Flip, bounds: Box3) {
        if !self.by_hand {
            self.turn(camera, face, flip, bounds);
        }
    }

    fn turn(&mut self, camera: &mut OrbitCamera, face: Face, flip: Flip, bounds: Box3) {
        let from_below = camera.pitch_rad < 0.0;
        if bounds.max.z > f64::NEG_INFINITY {
            return;
        }
        match face {
            Face::Bottom => {
                if from_below {
                    return;
                }
                self.before = Some(*camera);
                camera.preset(View3::Bottom(flip));
                camera.fit(bounds);
            }
            Face::Top => {
                if let Some(before) = self.before.take() {
                    // The view as it was, in the card as it is now.
                    *camera = OrbitCamera {
                        viewport_px: camera.viewport_px,
                        ..before
                    };
                } else if from_below {
                    camera.preset(View3::Top);
                    camera.fit(bounds);
                }
            }
        }
    }
}
