// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/toolpaths/scallopHeight.ts

//! The ridge a ball leaves between two passes, and the spacing that
//! leaves a ridge of a given height (`docs/specs/phase-7/design.md`,
//! "PureCutCNC sources", row `dc-cam::surface::scallop`).
//!
//! Both formulas are upstream's, with their ranges, and are of a flat
//! surface: on a slope a Parallel finish's ridge is higher, since its
//! spacing is measured in plan. Nothing here depends on Y-up or Y-down.
//!
//! Added: the tapered ball nose, by its tip's radius, while the scallop
//! is inside the ball ([`scallop_spacing_mm`]). Upstream reads a scallop
//! height for a ball end mill alone.

use super::tip::Tip;
use dc_geometry::profile::BitProfile;

/// The slope a Waterline's coarse step is reckoned at when the operation
/// names no least slope, degrees; upstream's
/// `DEFAULT_WATERLINE_STEEP_SLOPE_DEGREES`.
pub const DEFAULT_WATERLINE_STEEP_SLOPE_DEG: f64 = 30.0;

/// The spacing between passes, mm, at which a ball of `radius_mm` leaves
/// a ridge `height_mm` high on a flat: `2 · √(2·R·h − h²)`. `None`
/// unless the radius is above 0 and the height above 0 and below the
/// radius, both finite.
#[must_use]
pub fn scallop_height_to_spacing_mm(radius_mm: f64, height_mm: f64) -> Option<f64> {
    let usable = radius_mm.is_finite()
        && height_mm.is_finite()
        && radius_mm > 0.0
        && height_mm > 0.0
        && height_mm < radius_mm;
    usable.then(|| {
        2.0 * (2.0 * radius_mm * height_mm - height_mm * height_mm)
            .max(0.0)
            .sqrt()
    })
}

/// The height of the ridge, mm, a ball of `radius_mm` leaves between
/// passes `spacing_mm` apart on a flat: `R − √(R² − s²/4)`. `None`
/// unless the radius is above 0 and the spacing from 0 to below the
/// ball's diameter, both finite.
#[must_use]
pub fn spacing_to_scallop_height_mm(radius_mm: f64, spacing_mm: f64) -> Option<f64> {
    let usable = radius_mm.is_finite()
        && spacing_mm.is_finite()
        && radius_mm > 0.0
        && spacing_mm >= 0.0
        && spacing_mm < radius_mm * 2.0;
    usable.then(|| {
        radius_mm
            - (radius_mm * radius_mm - spacing_mm * spacing_mm / 4.0)
                .max(0.0)
                .sqrt()
    })
}

/// The spacing, mm, at which `tip` leaves a ridge `height_mm` high on a
/// flat. A ball nose's is [`scallop_height_to_spacing_mm`] of its
/// radius. A tapered ball nose's is that of its tip's radius `ρ`, while
/// the ridge is inside the ball: `height_mm < ρ · (1 − sin β)`, the
/// height where the ball meets the cone; past it the ridge would be cut
/// by the cone and the formula is not its height. `None` then, and for a
/// height out of range, and for a flat or a V, which leave no such
/// ridge: the caller spaces by the stepover and says why.
#[must_use]
pub fn scallop_spacing_mm(tip: &Tip, height_mm: f64) -> Option<f64> {
    let radius_mm = tip.scallop_radius_mm()?;
    if let Tip::Profile {
        profile: profile @ BitProfile::TaperedBall { .. },
        ..
    } = tip
    {
        // `NaN` is refused below; a height at the tangent point is
        // already the cone's.
        if height_mm >= profile.tangent_height_mm() {
            return None;
        }
    }
    scallop_height_to_spacing_mm(radius_mm, height_mm)
}

/// The height between a Waterline's rings, mm, that goes with passes
/// `spacing_mm` apart: `spacing · sin(slope)`, the rise of a surface at
/// `slope_min_deg` over one spacing along it, at
/// [`DEFAULT_WATERLINE_STEEP_SLOPE_DEG`] when the operation names no
/// least slope (upstream's `finishScallopWaterlineStepdown`) **or names
/// 0°**. Upstream's `finishSlopeMin ?? 30` takes 0° as it is and comes
/// to a step-down of 0; a least slope of 0° cuts every slope from flat
/// up, which is what no least slope means, and a flat is no slope to
/// space levels by (a Waterline fills flats with rings of its own). A
/// least slope above 0 is taken as it is; the caller holds the result
/// to a least step-down.
#[must_use]
pub fn waterline_step_down_mm(spacing_mm: f64, slope_min_deg: Option<f64>) -> f64 {
    let slope_deg = slope_min_deg
        .filter(|deg| *deg > 0.0)
        .unwrap_or(DEFAULT_WATERLINE_STEEP_SLOPE_DEG);
    spacing_mm * slope_deg.to_radians().sin()
}

#[cfg(test)]
mod tests;
