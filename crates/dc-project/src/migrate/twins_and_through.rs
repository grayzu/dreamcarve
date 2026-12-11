// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the step from version 33 to 34 asks of twins and depths from the
//! stock (`docs/specs/phase-7/twins-and-through-design.md`, "Format
//! 34"). The step changes nothing: every file of 33 reads as it was,
//! every depth a number and no operation a twin. It refuses a file
//! marked 33 that holds what only 34 can: an operation's `twin`, or a
//! `depth_mm` that is `"through"`, `"middle"` or `{ "leave_mm": … }`.
//!
//! The contour heightmap asks its own of the same step
//! ([`super::contour_heightmap::check_v33`]); [`check_v33`] is this
//! feature's half of it, and `v33_to_v34` runs both.

use serde_json::{Map, Value};

/// `Ok` when `root`, a file marked version 33, holds nothing of version
/// 34's twins or depths from the stock; else what it holds, naming the
/// value.
///
/// # Errors
///
/// The first operation with a `twin`, or with a `depth_mm` that is not
/// a number, a string with a unit or `null`.
pub(super) fn check_v33(root: &Map<String, Value>) -> Result<(), String> {
    let Some(operations) = root.get("operations").and_then(Value::as_array) else {
        return Ok(());
    };
    for (i, operation) in operations.iter().enumerate() {
        if operation.get("twin").is_some() {
            return Err(format!(
                "`operations[{i}].twin` names a twin, which a version 33 file cannot hold"
            ));
        }
        match operation.get("depth_mm") {
            Some(Value::String(word)) if word == "through" || word == "middle" => {
                return Err(format!(
                    "`operations[{i}].depth_mm` is \"{word}\", which a version 33 file cannot hold"
                ));
            }
            Some(Value::Object(_)) => {
                return Err(format!(
                    "`operations[{i}].depth_mm` is a Leave, which a version 33 file cannot hold"
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
