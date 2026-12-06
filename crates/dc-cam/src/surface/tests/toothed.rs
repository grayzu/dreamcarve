// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A flat part as thick as its stock, with shallow teeth along its top:
//! the character of the maintainer's `linear_ratchet.3mf` (12.7 × 130 ×
//! 6.35 mm in 6.35 mm stock, teeth 3 mm deep and 12 mm apart), whose
//! default Surface Rough was refused with "no level to cut at" on
//! 2026-12-06 and stopped the whole export.
//!
//! The bar here is 66 × 12 × 6 mm in 6 mm stock: a 6 mm block, then
//! five teeth 12 mm long, each rising 3 mm to the stock top and ending
//! in a wall. A valley between two teeth is, at a height, four times as
//! wide as the height is above its foot: 4 mm wide a millimetre up, at
//! the first level of a 2 mm step-down, so a 6.35 mm end mill fits in
//! none of them and a 3.175 mm cutter fits in all.

use super::{Stood, rough_of, stood};
use crate::generate_surface_rough;
use dc_geometry::Point;
use dc_geometry::mesh::shapes;
use dc_project::{Boundary, SurfaceRoughOp, ToolId};

/// Where the bar's corner is on the stock.
const BAR_AT: Point = Point::new(17.0, 34.0);

/// The toothed bar on the bottom of stock as thick as it.
pub(in crate::surface) fn toothed() -> Stood {
    stood(
        shapes::toothed_bar(5, 12.0, 12.0, 3.0, 3.0, 6.0),
        BAR_AT,
        0.0,
        6.0,
    )
}

/// A rough of the bar to the model's edge, leaving `leave_mm` across
/// and down, in steps of `step_down_mm`, with tool `tool`.
fn rough_with(tool: &str, step_down_mm: f64, leave_mm: f64) -> SurfaceRoughOp {
    SurfaceRoughOp {
        tool: ToolId::new(tool),
        boundary: Boundary::ToModelEdge,
        step_down_mm: Some(step_down_mm),
        leave_radial_mm: leave_mm,
        leave_axial_mm: leave_mm,
        ..rough_of(&["s"])
    }
}

/// The codes of `warnings`.
fn codes(warnings: &[crate::Warning]) -> Vec<&'static str> {
    warnings.iter().map(|w| w.code().as_str()).collect()
}

/// A rough whose tool fits nowhere has nothing to cut, which is no
/// error: it cuts nothing and says so (`surface_no_room`, as a Pocket's
/// `pocket_no_room`), and the operations after it still export. The
/// 6.35 mm end mill is wider than every valley of the bar at every
/// level, with a skin left or none.
#[test]
fn a_rough_too_wide_for_the_valleys_cuts_nothing_and_warns() {
    let bar = toothed();
    for leave_mm in [0.0, 0.3] {
        let (toolpath, warnings) =
            generate_surface_rough(&bar.project, &rough_with("t1", 2.0, leave_mm))
                .unwrap_or_else(|e| panic!("leaving {leave_mm}: {e}"));
        assert!(toolpath.moves.is_empty(), "leaving {leave_mm}");
        assert_eq!(codes(&warnings), ["surface_no_room"], "leaving {leave_mm}");
        let text = warnings[0].to_string();
        assert!(
            text.contains("6.35 mm") && text.contains("inside") && text.contains("outline"),
            "it says which: {text}"
        );
        assert!(text.contains("cuts nothing"), "{text}");
    }
}

/// The same bar with a cutter that fits: every valley is cleared at
/// each level its width allows, 5 and 4 mm above the stock's bottom
/// with a 3.175 mm cutter in 1 mm steps (a valley is 8 and 4 mm wide
/// there, and closed below), and nothing is said. The level logic
/// misses no material a tool can reach.
#[test]
fn a_rough_that_fits_the_valleys_clears_each_of_them() {
    let bar = toothed();
    let (toolpath, warnings) =
        generate_surface_rough(&bar.project, &rough_with("t2", 1.0, 0.0)).unwrap();
    assert!(
        !codes(&warnings).contains(&"surface_no_room"),
        "{warnings:?}"
    );
    let cuts: Vec<_> = crate::surface::parallel::tests::cuts(&toolpath)
        .into_iter()
        .flat_map(|(a, b, _)| [a, b])
        .collect();
    let lowest = cuts.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
    assert!((lowest - 4.0).abs() < 1e-9, "lowest at {lowest}");
    for tooth in 0..5 {
        // The valley's foot, at the wall of the tooth before it.
        let foot_mm = BAR_AT.x + 6.0 + 12.0 * f64::from(tooth);
        for (level_mm, wide_mm) in [(5.0, 8.0), (4.0, 4.0)] {
            let here = cuts.iter().any(|p| {
                (p.z - level_mm).abs() < 1e-9
                    && p.x > foot_mm
                    && p.x < foot_mm + wide_mm
                    && p.y > BAR_AT.y
                    && p.y < BAR_AT.y + 12.0
            });
            assert!(here, "valley {tooth} is not cut at {level_mm} mm");
        }
    }
    // No part of the cutter in a tooth: its edge keeps to the valley.
    for p in &cuts {
        let top_mm = bar.top_mm(Point::new(p.x, p.y));
        assert!(
            top_mm.is_none_or(|top_mm| p.z >= top_mm - 1e-9),
            "a cut at {p:?} under the bar's top {top_mm:?}"
        );
    }
}
