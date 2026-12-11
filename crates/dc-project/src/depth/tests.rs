// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A depth's forms in the file and the resolver (capabilities 195–197,
//! S32; design addendum, "The resolver").

use super::{Depth, Unresolved, resolve_depth_mm};
use dc_geometry::assert_approx_eq;

/// Reads `json` as an optional depth.
fn read(json: &str) -> Result<Option<Depth>, serde_json::Error> {
    #[derive(serde::Deserialize)]
    struct Field {
        #[serde(deserialize_with = "super::opt_depth")]
        depth_mm: Option<Depth>,
    }
    serde_json::from_str::<Field>(&format!("{{ \"depth_mm\": {json} }}")).map(|f| f.depth_mm)
}

#[test]
fn each_form_reads_and_writes() {
    for (json, depth) in [
        ("12.5", Some(Depth::Mm(12.5))),
        ("12", Some(Depth::Mm(12.0))),
        ("\"12.7 mm\"", Some(Depth::Mm(12.7))),
        ("\"through\"", Some(Depth::Through)),
        ("\"middle\"", Some(Depth::Middle)),
        (
            "{ \"leave_mm\": 0.5 }",
            Some(Depth::Leave { leave_mm: 0.5 }),
        ),
        ("null", None),
    ] {
        assert_eq!(read(json).unwrap(), depth, "{json}");
    }
    for (depth, json) in [
        (Depth::Mm(12.5), "12.5"),
        (Depth::Through, "\"through\""),
        (Depth::Middle, "\"middle\""),
        (Depth::Leave { leave_mm: 0.5 }, "{\"leave_mm\":0.5}"),
    ] {
        assert_eq!(serde_json::to_string(&depth).unwrap(), json);
    }
}

#[test]
fn inch_leave_reads() {
    assert_eq!(
        read("{ \"leave_mm\": \"1/32 in\" }").unwrap(),
        Some(Depth::Leave { leave_mm: 0.79375 })
    );
    assert_eq!(read("\"1/2 in\"").unwrap(), Some(Depth::Mm(12.7)));
}

#[test]
fn unknown_word_is_refused() {
    for json in [
        "\"Through\"",
        "\"stock\"",
        "\"mid\"",
        "{ \"leave\": 0.5 }",
        "{ \"leave_mm\": 0.5, \"other\": 1 }",
        "{}",
        "true",
    ] {
        assert!(read(json).is_err(), "{json}");
    }
}

#[test]
fn through_resolves_to_thickness_plus_allowance() {
    for allowance_mm in [0.0, 0.2] {
        for two_sided in [false, true] {
            let got = resolve_depth_mm(Some(Depth::Through), Some(18.0), two_sided, allowance_mm)
                .unwrap();
            assert_approx_eq!(got, 18.0 + allowance_mm, 0.0);
        }
    }
}

#[test]
fn leave_resolves_from_the_far_face() {
    let leave = Some(Depth::Leave { leave_mm: 0.5 });
    assert_approx_eq!(
        resolve_depth_mm(leave, Some(18.0), false, 0.2).unwrap(),
        17.5,
        1e-12
    );
    assert_approx_eq!(
        resolve_depth_mm(leave, Some(25.0), false, 0.2).unwrap(),
        24.5,
        1e-12
    );
}

#[test]
fn leave_zero_is_through() {
    let leave = Some(Depth::Leave { leave_mm: 0.0 });
    assert_approx_eq!(
        resolve_depth_mm(leave, Some(18.0), false, 0.2).unwrap(),
        18.2,
        1e-12
    );
}

#[test]
fn middle_resolves_to_half_plus_allowance() {
    assert_approx_eq!(
        resolve_depth_mm(Some(Depth::Middle), Some(18.0), true, 0.2).unwrap(),
        9.2,
        1e-12
    );
    assert_approx_eq!(
        resolve_depth_mm(Some(Depth::Middle), Some(18.0), true, 0.0).unwrap(),
        9.0,
        0.0
    );
}

#[test]
fn middle_one_sided_is_unresolved() {
    assert_eq!(
        resolve_depth_mm(Some(Depth::Middle), Some(18.0), false, 0.2),
        Err(Unresolved::MiddleOneSided)
    );
}

#[test]
fn no_thickness_is_unresolved() {
    for depth in [
        Depth::Through,
        Depth::Middle,
        Depth::Leave { leave_mm: 0.5 },
    ] {
        assert_eq!(
            resolve_depth_mm(Some(depth), None, true, 0.2),
            Err(Unresolved::NoThickness),
            "{depth:?}"
        );
    }
    assert_eq!(
        resolve_depth_mm(None, Some(18.0), true, 0.2),
        Err(Unresolved::Unset)
    );
    // A number is a number, thickness or none.
    assert_eq!(
        resolve_depth_mm(Some(Depth::Mm(5.0)), None, false, 0.2),
        Ok(5.0)
    );
}

#[test]
fn number_keeps_the_through_cut_rule() {
    let at = |d: f64, t: f64| resolve_depth_mm(Some(Depth::Mm(d)), Some(t), false, 0.2).unwrap();
    assert_approx_eq!(at(18.0, 18.0), 18.2, 1e-12);
    assert_approx_eq!(at(18.0, 17.9), 18.1, 1e-12);
    assert_approx_eq!(at(18.0, 19.0), 18.0, 0.0);
    assert_approx_eq!(at(18.0, 17.0), 18.0, 0.0);
}
