// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/scallopHeight.test.ts

//! The ports of `scallopHeight.test.ts`, and the tapered ball nose's
//! rule. Not ported: "a stored scallop height is inactive for a flat
//! endmill", which is [`scallop_spacing_mm`] of a flat tip here, and
//! "new ball-endmill finish operations store the tool default spacing
//! as a rounded cusp", which is of upstream's operation defaults.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::*;
use dc_geometry::assert_approx_eq;
use dc_project::test_support::{tool_ball_3_175, tool_tbn_fine, tool_tbn_ultra, tool_v_bit_90};

/// Ports "scallop height and spacing round-trip across the usable ball
/// radius".
#[test]
fn height_and_spacing_round_trip() {
    let radius_mm = 3.0;
    for height_mm in [0.0001, 0.01, 0.25, 1.0, 2.999] {
        let spacing_mm = scallop_height_to_spacing_mm(radius_mm, height_mm).unwrap();
        let back_mm = spacing_to_scallop_height_mm(radius_mm, spacing_mm).unwrap();
        assert_approx_eq!(back_mm, height_mm, 1e-12);
    }
}

/// Ports "invalid conversion domains return null instead of NaN".
#[test]
fn a_value_out_of_range_is_none_and_never_nan() {
    for value in [f64::NAN, f64::INFINITY, -1.0, 0.0, 3.0] {
        assert_eq!(scallop_height_to_spacing_mm(3.0, value), None, "{value}");
    }
    for value in [f64::NAN, f64::INFINITY, -1.0, 6.0] {
        assert_eq!(spacing_to_scallop_height_mm(3.0, value), None, "{value}");
    }
    for radius_mm in [f64::NAN, f64::INFINITY, 0.0, -3.0] {
        assert_eq!(scallop_height_to_spacing_mm(radius_mm, 0.1), None);
        assert_eq!(spacing_to_scallop_height_mm(radius_mm, 0.1), None);
    }
    // A spacing of nothing leaves no ridge.
    assert_eq!(spacing_to_scallop_height_mm(3.0, 0.0), Some(0.0));
}

/// Acceptance 179's figure: a 6 mm ball at a 0.05 mm scallop is spaced
/// `2 · √(2 · 3 · 0.05 − 0.05²)`.
#[test]
fn a_six_millimetre_ball_at_a_twentieth() {
    let spacing_mm = scallop_height_to_spacing_mm(3.0, 0.05).unwrap();
    assert_approx_eq!(spacing_mm, 2.0 * (0.3_f64 - 0.0025).sqrt(), 1e-12);
    assert_approx_eq!(spacing_mm, 1.090_871, 1e-6);
}

/// Ports "a stored scallop height is inactive for a flat endmill": a
/// flat and a V leave no ridge to reckon, and a ball nose spaces by its
/// radius.
#[test]
fn only_a_ball_or_a_tip_spaces_by_scallop() {
    assert_eq!(scallop_spacing_mm(&Tip::flat(2.0), 0.1), None);
    let v = Tip::of(&tool_v_bit_90()).unwrap();
    assert_eq!(scallop_spacing_mm(&v, 0.1), None);
    let ball = Tip::of(&tool_ball_3_175()).unwrap();
    assert_eq!(
        scallop_spacing_mm(&ball, 0.05),
        scallop_height_to_spacing_mm(1.5875, 0.05)
    );
    // Zero, and the radius or more, are the error of functional 148.
    assert_eq!(scallop_spacing_mm(&ball, 0.0), None);
    assert_eq!(scallop_spacing_mm(&ball, 1.5875), None);
}

/// Design, "Waterline and Constant scallop": a tapered ball nose's
/// scallop is of its tip's radius while it is inside the ball, `h <
/// ρ · (1 − sin β)`. The fine bit's tip is 1.143 mm at 6.7°, so its
/// ball ends 1.0096 mm up: 0.05 mm is of the ball, 1.01 mm is not. The
/// ultra-fine one's ball ends 0.3365 mm up.
#[test]
fn a_tapered_ball_nose_uses_its_tip_while_the_ridge_is_in_the_ball() {
    let fine = Tip::of(&tool_tbn_fine()).unwrap();
    let tangent_mm = 1.143 * (1.0 - 6.7_f64.to_radians().sin());
    assert_approx_eq!(tangent_mm, 1.0096, 1e-4);
    assert_eq!(
        scallop_spacing_mm(&fine, 0.05),
        scallop_height_to_spacing_mm(1.143, 0.05)
    );
    assert!(scallop_spacing_mm(&fine, tangent_mm - 1e-6).is_some());
    assert_eq!(scallop_spacing_mm(&fine, tangent_mm), None);
    assert_eq!(scallop_spacing_mm(&fine, 1.1), None);
    assert_eq!(scallop_spacing_mm(&fine, f64::NAN), None);
    // Half the spacing is then inside the ball's widest, `ρ · cos β`.
    let widest_mm = scallop_spacing_mm(&fine, tangent_mm - 1e-9).unwrap() / 2.0;
    assert!(
        widest_mm <= 1.143 * 6.7_f64.to_radians().cos(),
        "{widest_mm}"
    );

    let ultra = Tip::of(&tool_tbn_ultra()).unwrap();
    assert!(scallop_spacing_mm(&ultra, 0.3).is_some());
    assert_eq!(scallop_spacing_mm(&ultra, 0.34), None);
}

/// Ports "waterline derives its coarse Z increment from the steep
/// threshold": the spacing times the sine of the least slope, 30° when
/// the operation names none.
#[test]
fn a_waterlines_step_is_the_spacing_at_the_steep_slope() {
    let (radius_mm, spacing_mm) = (2.0, 1.0);
    let height_mm = spacing_to_scallop_height_mm(radius_mm, spacing_mm).unwrap();
    let from_height_mm = scallop_height_to_spacing_mm(radius_mm, height_mm).unwrap();
    assert_approx_eq!(
        waterline_step_down_mm(from_height_mm, None),
        spacing_mm * DEFAULT_WATERLINE_STEEP_SLOPE_DEG.to_radians().sin(),
        1e-12
    );
    assert_approx_eq!(
        waterline_step_down_mm(from_height_mm, Some(45.0)),
        spacing_mm * std::f64::consts::FRAC_PI_4.sin(),
        1e-12
    );
}

/// A least slope of 0° is no least slope at all (every slope from flat
/// up): its sine would make the step-down 0, which upstream's
/// `finishSlopeMin ?? 30` lets through. It takes the default 30° as an
/// absent one does; any other least slope is its own.
#[test]
fn a_least_slope_of_zero_steps_at_the_steep_slope() {
    let half = DEFAULT_WATERLINE_STEEP_SLOPE_DEG.to_radians().sin();
    assert_approx_eq!(waterline_step_down_mm(1.0, Some(0.0)), half, 1e-12);
    assert_approx_eq!(waterline_step_down_mm(1.0, Some(-0.0)), half, 1e-12);
    assert_approx_eq!(
        waterline_step_down_mm(1.0, Some(10.0)),
        10.0_f64.to_radians().sin(),
        1e-12
    );
}
