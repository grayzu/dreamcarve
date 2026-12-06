// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the Simulate step remembers between sessions (phase 6 functional
//! spec, capability 124): Quality, Colour, Layers (with phase 7's
//! model), Stock opacity (117a), the Uncut material switch, its
//! threshold, phase 7's gouge threshold (capability 152) and the last
//! Speed. They are the app's, written under `[simulation]` in
//! `gui.toml`; the project file holds nothing of the simulation.

use std::ops::RangeInclusive;

use dc_job::sim::{GOUGE_MM, GOUGE_RANGE_MM, Quality, UNCUT_MM, UNCUT_RANGE_MM};

use super::transport::Speed;

/// What colours a cut cell (capability 116). The uncut top keeps the
/// material's colour in all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Colouring {
    /// The one colour of the material.
    #[default]
    Material,
    /// The colour of the operation that cut the cell last.
    Operation,
    /// The cell's depth on the depth ramp.
    Depth,
}

impl Colouring {
    /// Every choice, in the control's order.
    pub const ALL: [Self; 3] = [Self::Material, Self::Operation, Self::Depth];

    /// Its name in `gui.toml`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Material => "material",
            Self::Operation => "operation",
            Self::Depth => "depth",
        }
    }

    /// The choice `name` names in `gui.toml`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == name)
    }
}

/// What is drawn besides the stock (capability 117).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layers {
    /// The tool, where it is.
    pub tool: bool,
    /// The cutting moves of the operation being shown, as lines.
    pub toolpath: bool,
    /// Its rapids, dashed.
    pub rapids: bool,
    /// The bed under the stock.
    pub bed: bool,
    /// The machine origin's axes.
    pub origin: bool,
    /// The project's models, as their own triangles in a pale colour,
    /// drawn with the cut stock (phase 7, capability 133).
    pub model: bool,
}

impl Default for Layers {
    /// The tool, the bed and the origin; the toolpath, its rapids and
    /// the model are off at first.
    fn default() -> Self {
        Self {
            tool: true,
            toolpath: false,
            rapids: false,
            bed: true,
            origin: true,
            model: false,
        }
    }
}

/// The stock's opacity the slider offers, percent (capability 117a): 10
/// so the stock never vanishes, 100 for a solid stock.
pub const STOCK_OPACITY_PERCENT: RangeInclusive<u32> = 10..=100;

/// What one step of the slider moves the stock's opacity, percent.
pub const STOCK_OPACITY_STEP_PERCENT: u32 = 5;

/// The Simulate step's preferences.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimPrefs {
    /// How finely the stock is divided.
    pub quality: Quality,
    /// What colours a cut cell.
    pub colouring: Colouring,
    /// What is drawn besides the stock.
    pub layers: Layers,
    /// Whether uncut material is highlighted and listed: off until it is
    /// turned on (capability 120).
    pub uncut_shown: bool,
    /// How far above the design the stock stands before it is uncut, mm.
    pub uncut_mm: f64,
    /// How far below what must stay the stock is before it is gouged,
    /// mm (phase 7, capability 152).
    pub gouges_mm: f64,
    /// The last Speed chosen; `None` until one is, and then a job opens
    /// at [`Speed::opening`].
    pub speed: Option<Speed>,
    /// How opaque the stock is drawn, percent (capability 117a): 100, a
    /// solid stock, until changed.
    pub stock_opacity_percent: u32,
}

impl Default for SimPrefs {
    fn default() -> Self {
        Self {
            quality: Quality::Standard,
            colouring: Colouring::default(),
            layers: Layers::default(),
            uncut_shown: false,
            uncut_mm: UNCUT_MM,
            gouges_mm: GOUGE_MM,
            speed: None,
            stock_opacity_percent: 100,
        }
    }
}

impl SimPrefs {
    /// The threshold, held to the range the check takes.
    #[must_use]
    pub fn uncut_mm(&self) -> f64 {
        let (least, most) = UNCUT_RANGE_MM;
        if self.uncut_mm.is_nan() {
            UNCUT_MM
        } else {
            self.uncut_mm.clamp(least, most)
        }
    }

    /// The gouge threshold, held to the range the check takes.
    #[must_use]
    pub fn gouges_mm(&self) -> f64 {
        let (least, most) = GOUGE_RANGE_MM;
        if self.gouges_mm.is_nan() {
            GOUGE_MM
        } else {
            self.gouges_mm.clamp(least, most)
        }
    }

    /// The stock's opacity, held to [`STOCK_OPACITY_PERCENT`].
    #[must_use]
    pub fn stock_opacity_percent(&self) -> u32 {
        self.stock_opacity_percent
            .clamp(*STOCK_OPACITY_PERCENT.start(), *STOCK_OPACITY_PERCENT.end())
    }
}

/// A quality's name in `gui.toml`.
#[must_use]
pub const fn quality_name(quality: Quality) -> &'static str {
    match quality {
        Quality::Draft => "draft",
        Quality::Standard => "standard",
        Quality::Fine => "fine",
    }
}

/// The quality `name` names in `gui.toml`.
#[must_use]
pub fn quality_named(name: &str) -> Option<Quality> {
    [Quality::Draft, Quality::Standard, Quality::Fine]
        .into_iter()
        .find(|q| quality_name(*q) == name)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use dc_geometry::assert_approx_eq;

    /// Capability 124's defaults: Standard, the material's colour, the
    /// toolpath and rapids off, uncut material off, its threshold 0.3 mm.
    #[test]
    fn the_defaults_are_the_specs() {
        let prefs = SimPrefs::default();
        assert_eq!(prefs.quality, Quality::Standard);
        assert_eq!(prefs.colouring, Colouring::Material);
        assert!(prefs.layers.tool && prefs.layers.bed && prefs.layers.origin);
        assert!(!prefs.layers.toolpath && !prefs.layers.rapids);
        assert!(!prefs.uncut_shown);
        assert_approx_eq!(prefs.uncut_mm(), 0.3, 1e-9);
        // Phase 7, capability 152: a gouge is 0.1 mm or more.
        assert_approx_eq!(prefs.gouges_mm(), 0.1, 1e-9);
        assert_eq!(prefs.speed, None);
    }

    #[test]
    fn names_round_trip_and_a_stranger_is_none() {
        for colouring in Colouring::ALL {
            assert_eq!(Colouring::parse(colouring.as_str()), Some(colouring));
        }
        for quality in [Quality::Draft, Quality::Standard, Quality::Fine] {
            assert_eq!(quality_named(quality_name(quality)), Some(quality));
        }
        assert_eq!(Colouring::parse("wood"), None);
        assert_eq!(quality_named("ultra"), None);
    }

    /// Capability 117a: the stock is solid until the slider moves, and
    /// an opacity from outside the slider's range (a hand-edited
    /// `gui.toml`) is held to it, so the stock never vanishes; a value
    /// inside it is kept as it is, off the slider's steps or not.
    #[test]
    fn stock_opacity_is_whole_and_held_to_its_range() {
        let mut prefs = SimPrefs::default();
        assert_eq!(prefs.stock_opacity_percent, 100);
        assert_eq!(prefs.stock_opacity_percent(), 100);
        for (set, want) in [(0, 10), (9, 10), (10, 10), (57, 57), (100, 100), (250, 100)] {
            prefs.stock_opacity_percent = set;
            assert_eq!(prefs.stock_opacity_percent(), want, "{set} %");
        }
        assert_eq!(STOCK_OPACITY_PERCENT, 10..=100);
        assert_eq!(STOCK_OPACITY_STEP_PERCENT, 5);
    }

    #[test]
    fn a_threshold_out_of_range_is_held_to_it() {
        let mut prefs = SimPrefs::default();
        for (set, want) in [(0.001, 0.05), (99.0, 5.0), (f64::NAN, 0.3), (1.25, 1.25)] {
            prefs.uncut_mm = set;
            assert_approx_eq!(prefs.uncut_mm(), want, 1e-9);
        }
        for (set, want) in [(0.001, 0.02), (99.0, 2.0), (f64::NAN, 0.1), (0.5, 0.5)] {
            prefs.gouges_mm = set;
            assert_approx_eq!(prefs.gouges_mm(), want, 1e-9);
        }
    }
}
