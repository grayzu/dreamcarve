// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the step from version 33 to 34 asks of Stop after
//! (`docs/specs/phase-7/stop-after.md`, capability 238). The step
//! changes nothing: no operation of 33 stops a program. It refuses a
//! file marked 33 whose operation holds `stop_after`.
//!
//! Twins, depths from the stock, contour heightmaps and rest roughing
//! ask their own of the same step; `v33_to_v34` runs every one.

use serde_json::{Map, Value};

/// `Ok` when `root`, a file marked version 33, holds no operation with
/// `stop_after`; else which operation does.
///
/// # Errors
///
/// The first operation that holds `stop_after`.
pub(super) fn check_v33(root: &Map<String, Value>) -> Result<(), String> {
    let Some(operations) = root.get("operations").and_then(Value::as_array) else {
        return Ok(());
    };
    for (i, operation) in operations.iter().enumerate() {
        if operation.get("stop_after").is_some() {
            return Err(format!(
                "`operations[{i}].stop_after` ends a program after the operation, which a version 33 file cannot hold"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn root(operations: Value) -> Map<String, Value> {
        let Value::Object(map) = json!({ "operations": operations }) else {
            unreachable!("an object")
        };
        map
    }

    /// An operation with `stop_after` is refused by name, whatever its
    /// kind; one without is not.
    #[test]
    fn a_stop_is_not_version_33() {
        assert_eq!(
            check_v33(&root(json!([
                { "kind": "profile" },
                { "kind": "bore", "stop_after": {} },
            ]))),
            Err("`operations[1].stop_after` ends a program after the operation, which a version 33 file cannot hold".to_owned())
        );
        assert_eq!(
            check_v33(&root(json!([{ "kind": "bore" }, { "kind": "profile" }]))),
            Ok(())
        );
    }
}
