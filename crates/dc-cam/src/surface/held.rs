// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Whether a surface operation cuts a model free
//! (`surface_frees_model`; phase 7 functional spec, capability 148; the
//! maintainer's decision of 2026-12-06). No upstream.
//!
//! A model is cut free when the cut round it reaches the stock's bottom
//! all the way round its outline: no stretch of the outline is left
//! joined to the stock standing beside it, at any height. It is worked
//! out from the [`Surface`] alone, the one the generator cuts on and
//! the safety pass makes again, and not from a simulation (S22).
//!
//! **How.** The targets' united outline is in parts, each one piece of
//! material. Round the outer edge of a part, every [`ASK_EVERY_MM`] or
//! less, the point where the cutter's centre runs along the model's
//! side is asked: the outline's point moved outwards by the cutter's
//! radius and what the operation leaves beside the models. There:
//!
//! - off the stock, nothing joins the model to anything;
//! - where the cutter may not be ([`Surface::domain_holds`]: a shape
//!   kept out of, a neighbouring model, a boundary's or a recess's
//!   edge), the stock stands and holds the model;
//! - else the cut goes down to the lowest the tip may be there: the
//!   operation's floor, a tab's top where a tab of a Profile round the
//!   model stands (or, in a project cut from two sides, a tab of the
//!   model's own), and where the surface continues beside the models (a
//!   heightmap's edge, the meshes' rim to the model's edge) that
//!   height, with what a rough leaves above the models. A cut that
//!   leaves less than [`FREE_SKIN_MM`] of stock under it holds nothing.
//!
//! A part is free when the cut goes through at every point asked, and
//! every target in it is named. A point in a notch of the outline
//! narrower than the cutter is not asked: what stands there stands on
//! the model.
//!
//! So *Around the model, down to its base* frees a model that stands on
//! the stock's bottom; *To the model's edge* frees one only when it is
//! widest at its very foot (a cone, a drafted wall), whose rim is the
//! bottom; a tab on a Profile round the model, a skin under it, or
//! stock kept beside it, holds it.
//!
//! Y-up: which side of the outline is outside is asked of the outline
//! (a point just off it), so no winding is read.

use super::boundary::BOUNDARY_TOLERANCE_MM;
use super::{DOMAIN_REACH_MM, Surface};
use crate::warning::Warning;
use dc_geometry::{Point, Region, area_mm2, intersection};

/// A skin of stock under a cut thinner than this holds nothing, mm. The
/// project's own measure of a through cut is exact (a depth within
/// `EPS_MM` of the thickness), but a rim is read from a mesh's faces
/// and stands a facet's rise above a model's true foot: 0.05 mm on the
/// tests' ball, more on a wall with a degree of draft.
pub(crate) const FREE_SKIN_MM: f64 = 0.2;

/// How far apart, at most, the outline is asked, mm: narrower than any
/// tab, and twice a stretch of the rim.
const ASK_EVERY_MM: f64 = 0.5;

/// How far off the outline a point is asked which side it is on, mm.
const SIDE_PROBE_MM: f64 = 1e-3;

impl Surface {
    /// The warnings for the models the operation cuts free (module
    /// docs), in the targets' order; none for a surface with nothing to
    /// cut.
    pub(crate) fn frees(&self) -> Vec<Warning> {
        if !self.warnings.is_empty() || self.floor_z_mm >= FREE_SKIN_MM {
            return Vec::new();
        }
        let free: Vec<&Region> = self
            .outline
            .iter()
            .filter(|part| self.cut_free(part))
            .collect();
        if free.is_empty() {
            return Vec::new();
        }
        self.targets
            .iter()
            .filter(|target| {
                free.iter().any(|part| {
                    let shared = intersection(
                        &target.outline,
                        std::slice::from_ref(*part),
                        BOUNDARY_TOLERANCE_MM,
                    );
                    area_mm2(&shared) > 0.5 * area_mm2(&target.outline)
                })
            })
            .map(|target| Warning::SurfaceFreesModel {
                op: self.op.clone(),
                instance: target.instance.clone(),
                to_edge: self.to_edge,
            })
            .collect()
    }

    /// True when the cut round `part`, one piece of the targets'
    /// outline, goes through the stock at every point asked round its
    /// outer edge, and at least one is asked.
    fn cut_free(&self, part: &Region) -> bool {
        let beside_mm = self.beside_mm;
        let on_stock = |p: Point| self.reach.stock.iter().any(|r| r.contains_point(p));
        let mut asked = 0_u32;
        for segment in part.outer().polyline().segments() {
            let length_mm = segment.length_mm();
            if !(length_mm.is_finite() && length_mm > 0.0) {
                continue;
            }
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a whole number from 1 to a million"
            )]
            let pieces = (length_mm / ASK_EVERY_MM).ceil().clamp(1.0, 1e6) as u32;
            for k in 0..pieces {
                // The middle of each piece: never a corner.
                let along_mm = length_mm * (f64::from(k) + 0.5) / f64::from(pieces);
                let Some((on, heading)) = segment.point_at(along_mm) else {
                    continue;
                };
                let reach = heading.x.hypot(heading.y);
                if !(reach.is_finite() && reach > 0.0) {
                    continue;
                }
                // Across the outline, one way and the other.
                let (ax, ay) = (heading.y / reach, -heading.x / reach);
                let off = |side: f64, by_mm: f64| {
                    Point::new(on.x + side * ax * by_mm, on.y + side * ay * by_mm)
                };
                let side = if part.contains_point(off(1.0, SIDE_PROBE_MM)) {
                    -1.0
                } else {
                    1.0
                };
                let p = off(side, beside_mm);
                if part.contains_point(p) {
                    // A notch narrower than the cutter.
                    continue;
                }
                asked += 1;
                if !on_stock(p) {
                    continue;
                }
                if !self.domain_holds(p, DOMAIN_REACH_MM) {
                    return false;
                }
                let floor_mm = self.floor_within(p, 0.0);
                let lowest_mm = self
                    .continued_at(p)
                    .map_or(floor_mm, |z_mm| (z_mm + self.leave_above_mm).max(floor_mm));
                if lowest_mm >= FREE_SKIN_MM {
                    return false;
                }
            }
        }
        asked > 0
    }
}
