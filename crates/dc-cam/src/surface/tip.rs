// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A cutter's shape as the surface operations read it
//! (`docs/specs/phase-7/design.md`, "Data model → dc-cam" and "The
//! drop"): how high above its tip its underside is at a distance from
//! its axis. Every cutter is a cylinder of its radius above that shape.
//!
//! Four cutters cut a surface: the end mill (flat), the ball nose, the
//! V-bit and the tapered ball nose. A drill and an engraving bit are
//! refused: the first has no shape a surface could be followed with,
//! and the second records none.

use crate::context::check_diameter;
use crate::error::{CamError, SurfaceCutterProblem};
use dc_geometry::profile::BitProfile;
use dc_project::{Tool, ToolKind};

/// The underside of a cutter, about its axis. Millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tip {
    /// A flat end: an end mill.
    Flat {
        /// Half the cutting diameter, mm.
        radius_mm: f64,
    },
    /// Half a ball: a ball nose.
    Ball {
        /// The ball's radius, half the cutting diameter, mm.
        radius_mm: f64,
    },
    /// A V-bit's cone or a tapered ball nose's ball and cone, as
    /// [`BitProfile`] has them, cut off at the cutting radius.
    Profile {
        /// The cross-section.
        profile: BitProfile,
        /// Half the cutting diameter, mm: where the cylinder begins.
        radius_mm: f64,
    },
}

impl Tip {
    /// The tip of `tool`.
    ///
    /// # Errors
    ///
    /// [`CamError::InvalidToolDiameter`] for a diameter that is not a
    /// positive number; [`CamError::VBitAngleRange`] for a V-bit whose
    /// angle is not between 0° and 180°;
    /// [`CamError::SurfaceCutter`] for a tapered ball nose with a value
    /// unset or out of range, and for a drill or an engraving bit, which
    /// no surface operation cuts with.
    pub fn of(tool: &Tool) -> Result<Self, CamError> {
        check_diameter(tool)?;
        let radius_mm = tool.diameter_mm / 2.0;
        let refused = |problem| CamError::SurfaceCutter {
            tool: tool.name.clone(),
            tool_id: tool.id.clone(),
            cutter: tool.cutter.describe(),
            problem,
        };
        match tool.cutter {
            ToolKind::EndMill => Ok(Self::Flat { radius_mm }),
            ToolKind::BallNose => Ok(Self::Ball { radius_mm }),
            ToolKind::VBit { included_angle_deg } => tool
                .carve_profile()
                .map(|profile| Self::Profile { profile, radius_mm })
                .ok_or_else(|| CamError::VBitAngleRange {
                    tool: tool.name.clone(),
                    tool_id: tool.id.clone(),
                    angle_deg: included_angle_deg,
                }),
            ToolKind::TaperedBallNose { .. } => tool
                .carve_profile()
                .map(|profile| Self::Profile { profile, radius_mm })
                .ok_or_else(|| refused(SurfaceCutterProblem::TaperedBallNoseUnusable)),
            ToolKind::Engraver | ToolKind::Drill => Err(refused(SurfaceCutterProblem::NoShape)),
        }
    }

    /// A flat tip of `radius_mm`: what Surface Rough cuts with whatever
    /// its cutter, since a ball of that radius is inside it.
    #[must_use]
    pub const fn flat(radius_mm: f64) -> Self {
        Self::Flat { radius_mm }
    }

    /// The cutter's radius, mm: half its cutting diameter. Beyond it in
    /// plan there is no cutter; within it and above the tip's shape
    /// there is nothing but cutter.
    #[must_use]
    pub const fn radius_mm(&self) -> f64 {
        match *self {
            Self::Flat { radius_mm }
            | Self::Ball { radius_mm }
            | Self::Profile { radius_mm, .. } => radius_mm,
        }
    }

    /// How high above the tip the cutter's underside is `d_mm` from its
    /// axis, mm: 0 under a flat; `R − √(R² − d²)` under a ball; a V-bit's
    /// `d / tan(α/2)`; a tapered ball nose's ball and then its cone. At
    /// the radius itself it is where the cylinder begins. It never
    /// falls as `d_mm` grows. `None` past the radius, where there is no
    /// cutter, and for a distance that is not a number; a distance
    /// below 0 is 0.
    #[must_use]
    pub fn height_mm(&self, d_mm: f64) -> Option<f64> {
        let radius_mm = self.radius_mm();
        if d_mm.is_nan() || d_mm > radius_mm {
            return None;
        }
        let d = d_mm.max(0.0);
        Some(match self {
            Self::Flat { .. } => 0.0,
            // `R − √(R² − d²)`, written to keep its digits near the axis.
            Self::Ball { .. } => {
                d * d / (radius_mm + ((radius_mm - d) * (radius_mm + d)).max(0.0).sqrt())
            }
            Self::Profile { profile, .. } => profile
                .height_mm(d)
                .or_else(|| profile.cap_height_mm())
                .unwrap_or(0.0),
        })
    }

    /// The radius a scallop between two passes is reckoned from, mm: a
    /// ball nose's ball, a tapered ball nose's tip. `None` for a flat
    /// and for a V-bit, which leave no such ridge.
    #[must_use]
    pub const fn scallop_radius_mm(&self) -> Option<f64> {
        match *self {
            Self::Ball { radius_mm } => Some(radius_mm),
            Self::Profile {
                profile: BitProfile::TaperedBall { tip_radius_mm, .. },
                ..
            } => Some(tip_radius_mm),
            Self::Flat { .. } | Self::Profile { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use crate::surface::test_tips;
    use dc_geometry::assert_approx_eq;
    use dc_project::test_support::{
        tool_6_35_upcut, tool_ball_3_175, tool_tbn_ultra, tool_v_bit_90,
    };

    /// The four cutters a surface is cut with, each with its radius: an
    /// end mill is flat, a ball nose a ball of half its diameter, and a
    /// V-bit and a tapered ball nose carry the profile every carve reads.
    #[test]
    fn four_cutters_have_tips() {
        assert_eq!(
            Tip::of(&tool_6_35_upcut()).unwrap(),
            Tip::Flat { radius_mm: 3.175 }
        );
        assert_eq!(
            Tip::of(&tool_ball_3_175()).unwrap(),
            Tip::Ball { radius_mm: 1.5875 }
        );
        let v = Tip::of(&tool_v_bit_90()).unwrap();
        assert!(
            matches!(
                v,
                Tip::Profile {
                    profile: BitProfile::VBit { .. },
                    ..
                }
            ),
            "{v:?}"
        );
        let tapered = Tip::of(&tool_tbn_ultra()).unwrap();
        assert!(
            matches!(tapered, Tip::Profile { profile: BitProfile::TaperedBall { .. }, radius_mm } if (radius_mm - 3.175).abs() < 1e-12),
            "{tapered:?}"
        );
        assert_approx_eq!(Tip::flat(2.0).radius_mm(), 2.0, 1e-15);
    }

    /// A drill and an engraving bit are refused by name, a tapered ball
    /// nose with a value unset too, and a V-bit that is flat: no surface
    /// is followed with a shape that is not known.
    #[test]
    fn a_drill_and_an_engraver_are_refused() {
        for cutter in [ToolKind::Drill, ToolKind::Engraver] {
            let tool = Tool {
                cutter,
                ..tool_6_35_upcut()
            };
            let refused = Tip::of(&tool).unwrap_err();
            assert!(
                matches!(
                    refused,
                    CamError::SurfaceCutter {
                        problem: SurfaceCutterProblem::NoShape,
                        ..
                    }
                ),
                "{refused:?}"
            );
        }
        let drill = Tool {
            cutter: ToolKind::Drill,
            ..tool_6_35_upcut()
        };
        assert_eq!(
            Tip::of(&drill).unwrap_err().to_string(),
            "tool `6.35 mm upcut` is a drill, which no surface operation cuts with; use an end mill, a ball nose, a V-bit or a tapered ball nose"
        );
        let unset = Tool {
            cutter: ToolKind::TaperedBallNose {
                tip_diameter_mm: None,
                taper_angle_deg: Some(6.7),
                flute_length_mm: Some(19.05),
            },
            ..tool_tbn_ultra()
        };
        assert!(matches!(
            Tip::of(&unset),
            Err(CamError::SurfaceCutter {
                problem: SurfaceCutterProblem::TaperedBallNoseUnusable,
                ..
            })
        ));
        let flat_v = Tool {
            cutter: ToolKind::VBit {
                included_angle_deg: 180.0,
            },
            ..tool_v_bit_90()
        };
        assert!(matches!(
            Tip::of(&flat_v),
            Err(CamError::VBitAngleRange { .. })
        ));
        let no_size = Tool {
            diameter_mm: 0.0,
            ..tool_ball_3_175()
        };
        assert!(matches!(
            Tip::of(&no_size),
            Err(CamError::InvalidToolDiameter { .. })
        ));
    }

    /// The closed forms of "The drop": flat 0, ball `R − √(R² − d²)`, V
    /// `d / tan(α/2)`, and a tapered ball nose's ball below its tangent
    /// point and cone above it.
    #[test]
    fn the_underside_is_each_cutters_closed_form() {
        let flat = Tip::flat(3.0);
        assert_approx_eq!(flat.height_mm(0.0).unwrap(), 0.0, 1e-15);
        assert_approx_eq!(flat.height_mm(3.0).unwrap(), 0.0, 1e-15);

        let ball = Tip::Ball { radius_mm: 3.0 };
        assert_approx_eq!(ball.height_mm(0.0).unwrap(), 0.0, 1e-15);
        assert_approx_eq!(
            ball.height_mm(1.5).unwrap(),
            3.0 - (9.0_f64 - 2.25).sqrt(),
            1e-12
        );
        assert_approx_eq!(ball.height_mm(3.0).unwrap(), 3.0, 1e-12);

        // A 90° V: as high as it is far out.
        let v = Tip::of(&tool_v_bit_90()).unwrap();
        assert_approx_eq!(v.height_mm(1.25).unwrap(), 1.25, 1e-12);
        assert_approx_eq!(v.height_mm(v.radius_mm()).unwrap(), v.radius_mm(), 1e-12);

        // The ultra-fine tapered ball nose: a 0.381 mm ball, 6.7° a
        // side, cut off at 3.175 mm.
        let tapered = Tip::of(&tool_tbn_ultra()).unwrap();
        let Tip::Profile { profile, radius_mm } = tapered else {
            panic!("{tapered:?}");
        };
        let (rho, beta) = (0.381_f64, 6.7_f64.to_radians());
        // In the ball.
        assert_approx_eq!(
            tapered.height_mm(0.2).unwrap(),
            rho - (rho * rho - 0.04).sqrt(),
            1e-12
        );
        // On the cone: `r / tan β − δ`, `δ = ρ (1 / sin β − 1)`.
        let delta = rho * (1.0 / beta.sin() - 1.0);
        assert_approx_eq!(
            tapered.height_mm(2.0).unwrap(),
            2.0 / beta.tan() - delta,
            1e-9
        );
        // At the radius itself: where the cylinder begins.
        assert_approx_eq!(
            tapered.height_mm(radius_mm).unwrap(),
            profile.cap_height_mm().unwrap(),
            1e-12
        );
    }

    /// What the drop's proof needs of every tip: the underside never
    /// falls going outward, starts at 0, and ends at the radius.
    #[test]
    fn the_underside_never_falls_going_out() {
        for (name, tip) in test_tips() {
            let radius_mm = tip.radius_mm();
            assert_approx_eq!(tip.height_mm(0.0).unwrap(), 0.0, 1e-15);
            assert_approx_eq!(tip.height_mm(-1.0).unwrap(), 0.0, 1e-15);
            assert!(tip.height_mm(radius_mm * 1.000_001).is_none(), "{name}");
            assert!(tip.height_mm(f64::NAN).is_none(), "{name}");
            let mut before_mm = 0.0;
            for step in 0..=2000 {
                let d_mm = radius_mm * f64::from(step) / 2000.0;
                let height_mm = tip
                    .height_mm(d_mm)
                    .unwrap_or_else(|| panic!("{name}: no cutter at {d_mm}"));
                assert!(
                    height_mm >= before_mm - 1e-12,
                    "{name}: the underside falls at {d_mm}: {before_mm} to {height_mm}"
                );
                before_mm = height_mm;
            }
        }
    }

    /// Design, "Waterline and Constant scallop": a scallop is reckoned
    /// from a ball's radius and from a tapered ball nose's tip; a flat
    /// and a V have none.
    #[test]
    fn a_scallop_is_of_the_ball_or_the_tip() {
        assert_eq!(Tip::flat(3.0).scallop_radius_mm(), None);
        assert_eq!(Tip::Ball { radius_mm: 3.0 }.scallop_radius_mm(), Some(3.0));
        assert_eq!(Tip::of(&tool_v_bit_90()).unwrap().scallop_radius_mm(), None);
        assert_eq!(
            Tip::of(&tool_tbn_ultra()).unwrap().scallop_radius_mm(),
            Some(0.381)
        );
    }
}
