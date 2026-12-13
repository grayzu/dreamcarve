// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

#![doc = include_str!("../README.md")]

mod align;
pub mod app;
pub mod arrange;
pub mod array;
pub mod clipboard;
pub mod command;
pub mod edit;
pub mod editor;
mod error;
pub mod export;
pub mod fonts;
pub mod formula;
pub mod generation;
pub mod history;
pub mod import;
pub mod items;
pub mod library;
pub mod links;
pub mod mirror;
pub mod mixed;
pub mod model_tabs;
pub mod models;
pub mod onboarding;
pub mod operations;
pub mod origin;
pub mod pictures;
pub mod prefs;
pub mod problems;
pub mod project;
pub mod properties;
pub mod reach;
pub mod scene;
pub mod selection;
pub mod shape;
pub mod sides;
pub mod sim;
pub mod snap;
pub mod status;
pub mod steps;
pub mod strings;
pub mod text;
pub mod tool;
pub mod tools;
pub mod tree;
pub mod twins;
pub mod units;
pub mod view;
pub mod viewport;
pub mod warnings;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use app::{App, Opened};
pub use command::{Command, CopyLink};
pub use error::{CommandError, KeepsTwoSides, ModelTabRefusal};
pub use generation::{
    FinishJob, Generation, Job, JobResult, OperationResult, Progress, SnapshotId, Work,
};
pub use history::LabelledHistory;
pub use prefs::{DrawingPrefs, Panels, Prefs, Theme, WindowGeometry};
pub use scene::Scene;
pub use selection::{ClickMode, Selection};
pub use snap::{Pointer, SnapKind, SnapSettings, Snapped};
pub use strings::{StrKey, Strings};
pub use tool::{Drawing, Tool};
pub use view::{ColourMode, View, Visibility};
pub use viewport::camera::{Camera, Pos};
pub use viewport::pick::Hit;
