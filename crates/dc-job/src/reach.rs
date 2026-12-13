// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What a Surface Rough leaves unreached, and the share of it a smaller
//! bit's rest rough would reach (`docs/specs/phase-7/rest-rough.md`,
//! capabilities 244 to 247): advice the window works out when it is
//! asked for, off its own thread, never while generating.
//!
//! The arithmetic is `dc-cam`'s ([`surface_unreached`],
//! [`rest_reach_share`]); here is the rest rough a share is worked out
//! for, made as *Add rest rough* makes it ([`rest_rough_of`]), so the
//! share is the one building that rest rough would give.

pub use dc_cam::surface::{PLACE_MIN_MM2, Unreached, rest_reach_share, surface_unreached};
use dc_project::{OperationId, SurfaceOrder, SurfaceRoughOp, ToolId};

/// The rest rough *Add rest rough* makes of `rough` with tool `tool`
/// (capability 225), under `id`, an id no operation of the project has:
/// every setting copied, Leave across and down included, resting on
/// `rough`, by area, with no twin. Its name is still the rough's; the
/// command gives it its own.
#[must_use]
pub fn rest_rough_of(rough: &SurfaceRoughOp, tool: &ToolId, id: OperationId) -> SurfaceRoughOp {
    SurfaceRoughOp {
        id,
        tool: tool.clone(),
        rest_of: Some(rough.id.clone()),
        order: SurfaceOrder::ByArea,
        twin: None,
        stop_after: None,
        ..rough.clone()
    }
}

/// `share`, from 0 to 1, as the window says it: a whole percent
/// (capability 245), 100 only when nothing is left.
#[must_use]
pub fn whole_percent(share: f64) -> u8 {
    let percent = (share.clamp(0.0, 1.0) * 100.0).round();
    let percent = if percent >= 100.0 && share < 1.0 {
        99.0
    } else {
        percent
    };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0 to 100"
    )]
    let whole = percent as u8;
    whole
}
