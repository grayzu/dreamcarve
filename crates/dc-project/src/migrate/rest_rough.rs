// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the step from version 33 to 34 asks of rest roughing
//! (`docs/specs/phase-7/rest-rough-design.md`, "The field"). The step
//! changes nothing: no Surface Rough of 33 rests on another. It refuses
//! a file marked 33 whose Surface Rough holds `rest_of`.
//!
//! Twins, depths from the stock and contour heightmaps ask their own of
//! the same step; `v33_to_v34` runs every one.

use serde_json::{Map, Value};

/// `Ok` when `root`, a file marked version 33, holds no Surface Rough
/// with `rest_of`; else which operation does.
///
/// # Errors
///
/// The first Surface Rough that holds `rest_of`.
pub(super) fn check_v33(root: &Map<String, Value>) -> Result<(), String> {
    let Some(operations) = root.get("operations").and_then(Value::as_array) else {
        return Ok(());
    };
    for (i, operation) in operations.iter().enumerate() {
        if operation.get("kind").and_then(Value::as_str) == Some("surface_rough")
            && operation.get("rest_of").is_some()
        {
            return Err(format!(
                "`operations[{i}].rest_of` makes a Surface Rough a rest rough, which a version 33 file cannot hold"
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

    /// A Surface Rough with `rest_of` is refused by name; a Pocket's
    /// `rest_of`, which 33 holds, and a rough without one are not.
    #[test]
    fn a_rest_rough_is_not_version_33() {
        let refused = check_v33(&root(json!([
            { "kind": "pocket", "rest_of": "o1" },
            { "kind": "surface_rough", "rest_of": "o1" },
        ])));
        assert_eq!(
            refused,
            Err("`operations[1].rest_of` makes a Surface Rough a rest rough, which a version 33 file cannot hold".to_owned())
        );
        assert_eq!(
            check_v33(&root(json!([
                { "kind": "pocket", "rest_of": "o1" },
                { "kind": "surface_rough" },
            ]))),
            Ok(())
        );
    }
}
