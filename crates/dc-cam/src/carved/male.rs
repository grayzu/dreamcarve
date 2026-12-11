// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The male follows the surface
//! (`docs/specs/phase-7/both-ways-and-carved-inlay.md`, capabilities 209
//! and 210; design addendum, "The male").
//!
//! The male of an Inlay on the model's surface is cut on a project of
//! its own, [`Male::project`]: the project on the male board
//! ([`Project::on_male_board`], which sizes the board and moves the
//! design so the male's mirror centres it: one transform `W`), with
//!
//! - **the plug's face**, a heightmap model `F(W(p)) = K − C(p)` read on
//!   the carved surface `C`'s own cells over the area `Am` (the band
//!   grown by the Surface margin), mirrored by reversing each row, its
//!   highest point at the board's top: `K = T_m + min C`;
//! - **the area**, a closed shape of `W(Am)`;
//! - **the relief's own** Surface Roughs and Surface Finishes before the
//!   Inlay that name its models, each with its targets the face and its
//!   boundary *Inside shapes* of the area;
//! - the Inlay itself, its surface the face.
//!
//! The male's carve is then the female machinery on that project: the
//! flat male re-heighted from the face less `D − G` ([`super::onto_surface`]).

use dc_geometry::{EPS_MM, Point, Polyline, Rect, Region, Transform};
use dc_project::{
    Board, Boundary, DefinitionId, FeatureDefinition, FeatureInstance, HeightmapModel, InlayOp,
    InstanceId, Model, ModelId, ModelShape, Operation, OperationId, PictureData, Project,
    SurfaceMale,
};
use std::sync::Arc;

use super::{CarvedSurface, finish_of};
use crate::error::CamError;
use crate::surface::{FINE_CELL_MM, Surface};

/// The id of the plug face's model, definition (with `d-`) and
/// instance in [`Male::project`].
pub const FACE_ID: &str = "plug-face";

/// The id of the area's definition (with `d-`) and instance in
/// [`Male::project`].
pub const AREA_ID: &str = "plug-area";

/// The face's least height range, mm: a level surface's face is a
/// heightmap all white over this.
const LEAST_SPAN_MM: f64 = 0.01;

/// The male of an Inlay on the model's surface, worked out once.
#[derive(Debug, Clone)]
pub struct Male {
    /// The male board's project (module docs).
    pub project: Project,
    /// The board and `W` ([`dc_project::surface_male`]).
    pub board: SurfaceMale,
    /// `W` as a transform: the stock's plan to the male board's.
    pub transform: Transform,
    /// The carved surface `C` over the area, on the stock.
    pub carved: CarvedSurface,
    /// The area `Am`, on the stock.
    pub area: Vec<Region>,
    /// The face's instance in [`Male::project`].
    pub face: InstanceId,
    /// `K`, mm: the face is `K − C`.
    pub k_mm: f64,
    /// The lowest and highest `C` over the area, mm.
    pub c_range_mm: (f64, f64),
    /// The board's thickness the plug needs, mm: `Raise + (D − G) + P`
    /// and the rise of `C` over the area.
    pub needed_thickness_mm: f64,
    /// The relief operations copied onto the face, in list order.
    pub copies: Vec<OperationId>,
}

impl Male {
    /// The plug's face at `q`, a point of the male board, mm: `K −
    /// C(W⁻¹(q))`; `None` off the carved surface's grid.
    #[must_use]
    pub fn face_at(&self, q: Point) -> Option<f64> {
        let p = self.board.w_inverse(q);
        Some(self.k_mm - self.carved.at_mm(p)?)
    }

    /// The Inlay as [`Male::project`] holds it: its surface the face.
    ///
    /// # Errors
    ///
    /// [`CamError::Internal`] when it is not there, a defect.
    pub fn inlay(&self, id: &OperationId) -> Result<&InlayOp, CamError> {
        self.project
            .operations
            .iter()
            .find_map(|o| match o {
                Operation::Inlay(inlay) if &inlay.id == id => Some(inlay),
                _ => None,
            })
            .ok_or_else(|| CamError::internal("the male's project lost its Inlay"))
    }
}

/// The male of Inlay `op` on the model's surface in `project` (module
/// docs).
///
/// # Errors
///
/// [`CamError::InlaySurfaceNotCarved`] with no relief finish; what the
/// Inlay's values refuse; [`CamError::MissingThickness`] while the male
/// board has none; [`CamError::InlayMaleBoardSmall`] for a set size
/// smaller than the area needs; [`CamError::InlayMaleBoardTooThin`];
/// and what the surface and the geometry refuse.
pub fn male_of(project: &Project, op: &InlayOp) -> Result<Male, CamError> {
    // Slice 56, red: not built; refused, never cut flat.
    let _ = project;
    Err(CamError::SurfaceNotBuilt {
        op: op.id.clone(),
        name: op.name.clone(),
        kind: "male of an Inlay on the model's surface",
    })
}

/// `regions` placed by `transform`, nested again (a mirror reverses
/// their winding).
fn placed_regions(regions: &[Region], transform: Transform) -> Result<Vec<Region>, CamError> {
    let contours = regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| {
            let placed = transform.apply_polyline(c.polyline())?;
            Ok(dc_geometry::Contour::new(placed)?)
        })
        .collect::<Result<Vec<_>, CamError>>()?;
    Ok(dc_geometry::nest(contours)?.0)
}

/// Adds to `project` a definition `d-<id>` of `profiles` and an instance
/// `id` of it placed by `transform`, of `model` when one is named, from
/// `z.0` to `z.1`.
fn add_shape(
    project: &mut Project,
    id: &str,
    model: Option<ModelId>,
    profiles: Vec<Polyline>,
    transform: Transform,
    z: Option<(f64, f64)>,
) {
    let definition = FeatureDefinition {
        id: DefinitionId::new(format!("d-{id}")),
        name: id.to_owned(),
        shape: None,
        profiles,
        model,
    };
    project.instances.push(FeatureInstance {
        id: InstanceId::new(id),
        definition: definition.id.clone(),
        transform,
        name: id.to_owned(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: z.map(|(_, top)| top),
        z_bottom_mm: z.map(|(bottom, _)| bottom),
    });
    project
        .definitions
        .insert(definition.id.clone(), definition);
}
