// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Surface Rough against PureCutCNC's two rough fixtures
//! (`docs/specs/phase-7/functional.md`, acceptance 177;
//! `docs/specs/phase-7/design.md`, open question 8).
//!
//! Compared at the toolpath: `tests/golden/<case>/toolpath.json` is
//! PureCutCNC's toolpath in its own frame (inches, Y-down, the origin's Y
//! at 3 in), and DreamCarve's is [`dc_cam::generate_surface_rough`]'s on
//! the case's `dreamcarve.dcv`. No program is compared: none is written
//! for a surface operation until phase 7's slice 12, which moves these
//! cases to `crates/dc-gcode/tests/golden.rs` and `program.nc`.
//!
//! What holds today is in each test; what the design asks and does not
//! hold yet, each level's rings as sets within 0.01 mm, is in the two
//! ignored tests, with the reason in each case's README.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_geometry::{Point, Point3};
use dc_project::Operation;
use std::collections::BTreeMap;

/// A level cutting move, from and to, mm, project space.
type Cut = (Point3, Point3);

/// Each level's cuts, by its height in tenths of a micron.
type Levels = BTreeMap<i64, Vec<Cut>>;

/// The spacing of the points a cut is compared at, mm.
const SAMPLE_MM: f64 = 0.25;

/// What the design asks of rough parity, mm.
const STRICT_MM: f64 = 0.01;

fn golden_dir(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
}

/// The level a cut is at, if it stays at one height and moves in plan.
fn level_of((a, b): Cut) -> Option<i64> {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a height in tenths of a micron is far inside an i64"
    )]
    ((a.z - b.z).abs() < 1e-6 && a.xy().distance_to(b.xy()) > 1e-9)
        .then(|| (a.z * 1e4).round() as i64)
}

fn by_level(cuts: impl Iterator<Item = Cut>) -> Levels {
    let mut levels = Levels::new();
    for cut in cuts {
        if let Some(level) = level_of(cut) {
            levels.entry(level).or_default().push(cut);
        }
    }
    levels
}

/// PureCutCNC's level cuts for case `name`, mapped to DreamCarve's
/// project space: `x = 25.4 · x`, `y = 25.4 · (3 − y)`, `z = 25.4 · z`.
fn golden(name: &str) -> Levels {
    let text = std::fs::read_to_string(golden_dir(name).join("toolpath.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let point = |v: &serde_json::Value| {
        let of = |axis: &str| v[axis].as_f64().expect("a coordinate");
        Point3::new(of("x") * 25.4, (3.0 - of("y")) * 25.4, of("z") * 25.4)
    };
    let moves = json[0]["toolpath"]["moves"].as_array().expect("moves");
    by_level(
        moves
            .iter()
            .filter(|m| m["kind"] == "cut")
            .map(|m| (point(&m["from"]), point(&m["to"]))),
    )
}

/// DreamCarve's level cuts for case `name`: its project's Surface Rough,
/// generated, which raises no warning.
fn ours(name: &str) -> Levels {
    let bytes = std::fs::read(golden_dir(name).join("dreamcarve.dcv")).unwrap();
    let loaded = dc_project::load(&bytes).unwrap();
    assert!(!loaded.has_errors(), "{name}: {:?}", loaded.problems);
    let project = loaded.project;
    let op = project
        .operations
        .iter()
        .find_map(|op| match op {
            Operation::SurfaceRough(rough) => Some(rough),
            _ => None,
        })
        .expect("the case has a Surface Rough");
    let (toolpath, warnings) = dc_cam::generate_surface_rough(&project, op).unwrap();
    assert!(warnings.is_empty(), "{name}: {warnings:?}");
    by_level(
        toolpath
            .moves
            .windows(2)
            .filter(|w| w[1].is_cut())
            .map(|w| (w[0].to, w[1].to)),
    )
}

/// The distance in plan from `p` to `cut`, mm.
fn distance_mm(p: Point, (a, b): Cut) -> f64 {
    let (a, b) = (a.xy(), b.xy());
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// How far the farthest sampled point of `from` is from the cuts of
/// `to`, mm.
fn farthest_mm(from: &[Cut], to: &[Cut]) -> f64 {
    let mut farthest = 0.0_f64;
    for &(a, b) in from {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a few hundred samples"
        )]
        let steps = (a.xy().distance_to(b.xy()) / SAMPLE_MM).ceil().max(1.0) as u32;
        for k in 0..=steps {
            let t = f64::from(k) / f64::from(steps);
            let p = Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
            let nearest = to
                .iter()
                .map(|cut| distance_mm(p, *cut))
                .fold(f64::INFINITY, f64::min);
            farthest = farthest.max(nearest);
        }
    }
    farthest
}

fn length_mm(cuts: &[Cut]) -> f64 {
    cuts.iter().map(|(a, b)| a.xy().distance_to(b.xy())).sum()
}

/// Both programs' levels for `name`, which are at the same heights:
/// each level's Z, the flats' levels and the floor among them.
fn levels(name: &str) -> (Levels, Levels) {
    let (golden, ours) = (golden(name), ours(name));
    assert_eq!(
        golden.keys().collect::<Vec<_>>(),
        ours.keys().collect::<Vec<_>>(),
        "{name}: the levels' heights, in tenths of a micron"
    );
    (golden, ours)
}

/// Each level's cuts as sets, both ways, within `allowed_mm`, and the
/// lengths cut within `length_fraction` of each other.
fn compare(name: &str, allowed_mm: f64, length_fraction: f64) -> Result<(), String> {
    let (golden, ours) = levels(name);
    for (level, golden_cuts) in &golden {
        let ours_cuts = &ours[level];
        let (out, back) = (
            farthest_mm(golden_cuts, ours_cuts),
            farthest_mm(ours_cuts, golden_cuts),
        );
        if out > allowed_mm || back > allowed_mm {
            return Err(format!(
                "{name}, level {level}: PureCutCNC's cuts are up to {out:.4} mm from DreamCarve's and DreamCarve's up to {back:.4} mm from PureCutCNC's, over {allowed_mm}"
            ));
        }
        let (g, o) = (length_mm(golden_cuts), length_mm(ours_cuts));
        if (g - o).abs() > length_fraction * g {
            return Err(format!(
                "{name}, level {level}: PureCutCNC cuts {g:.2} mm and DreamCarve {o:.2} mm"
            ));
        }
    }
    Ok(())
}

/// The block: the same 19 levels, and at each the two programs' cuts
/// within 1.2 mm of each other with their lengths within 2.5 %. The
/// 1.2 mm is the envelope's corners, round here and square upstream
/// (the case's README).
#[test]
fn surface_block_rough() {
    assert_eq!(levels("surface-block-rough").0.len(), 19);
    compare("surface-block-rough", 1.2, 0.025).unwrap();
}

/// The model in a pocket: the same 5 levels, the lowest the Pocket's
/// floor and what is left above it, and every cut of PureCutCNC's within
/// 0.1 mm of one of DreamCarve's at its level. DreamCarve cuts more: it
/// clears round the model's whole outline (the case's README).
#[test]
fn surface_model_in_pocket_rough() {
    let name = "surface-model-in-pocket-rough";
    let (golden, ours) = levels(name);
    assert_eq!(golden.len(), 5);
    assert_eq!(golden.keys().next(), Some(&137_160));
    for (level, golden_cuts) in &golden {
        let out = farthest_mm(golden_cuts, &ours[level]);
        assert!(out <= 0.1, "{name}, level {level}: {out} mm");
    }
}

/// What the design's open question 8 asks: each level's rings as sets
/// within 0.01 mm.
#[test]
#[ignore = "the ring round the model has round corners here and mitred ones in PureCutCNC, up to 1.08 mm apart (tests/golden/surface-block-rough/README.md); the maintainer's to settle"]
fn surface_block_rough_strict() {
    compare("surface-block-rough", STRICT_MM, 0.001).unwrap();
}

/// As [`surface_block_rough_strict`], for the model in a pocket.
#[test]
#[ignore = "DreamCarve's envelope is the model's stored outline, PureCutCNC's its section at the pocket's floor, so DreamCarve clears round the whole plate (tests/golden/surface-model-in-pocket-rough/README.md); the maintainer's to settle"]
fn surface_model_in_pocket_rough_strict() {
    compare("surface-model-in-pocket-rough", STRICT_MM, 0.001).unwrap();
}
