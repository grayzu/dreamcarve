// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the step from version 33 to 34 asks of contour heightmaps
//! (`docs/specs/phase-7/contour-heightmap-design.md`, "Format 34"). The
//! step changes nothing: no file of 33 holds a model of `kind`
//! `contour`. It refuses a file marked 33 that holds one.
//!
//! Twins and depths from the stock ask their own of the same step
//! ([`super::twins_and_through::check_v33`]); `v33_to_v34` runs both.

use serde_json::{Map, Value};

/// `Ok` when `root`, a file marked version 33, holds no contour
/// heightmap; else which model is one.
///
/// # Errors
///
/// The first model whose `shape.kind` is `contour`.
pub(super) fn check_v33(root: &Map<String, Value>) -> Result<(), String> {
    let Some(models) = root.get("models").and_then(Value::as_array) else {
        return Ok(());
    };
    for (i, model) in models.iter().enumerate() {
        let kind = model
            .get("shape")
            .and_then(|shape| shape.get("kind"))
            .and_then(Value::as_str);
        if kind == Some("contour") {
            return Err(format!(
                "`models[{i}]` is a contour heightmap, which a version 33 file cannot hold"
            ));
        }
    }
    Ok(())
}
