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
//! flat male re-heighted from the face less `D − G` (`onto_surface`).

use dc_geometry::{EPS_MM, Point, Polyline, Rect, Region, Transform};
use dc_project::{
    Board, Boundary, DefinitionId, FeatureDefinition, FeatureInstance, HeightmapModel, InlayOp,
    InlaySurface, InstanceId, Model, ModelId, ModelShape, Operation, OperationId, PictureData,
    Project, SurfaceMale,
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
    let Planned {
        surface,
        board,
        mut male,
        transform,
        area_on_board,
        area,
        carved,
        range,
        needed_thickness_mm,
    } = planned(project, op)?;
    let thickness_mm = board.board.thickness_mm.ok_or(CamError::MissingThickness)?;
    let rise_mm = range.1 - range.0;
    if thickness_mm + EPS_MM < needed_thickness_mm {
        return Err(CamError::InlayMaleBoardTooThin {
            op: op.id.clone(),
            needed_mm: needed_thickness_mm,
            board_mm: thickness_mm,
        });
    }
    let grid = carved.grid();
    let (nx, ny) = (grid.nx(), grid.ny());
    let k_mm = thickness_mm + range.0;
    let span_mm = rise_mm.max(LEAST_SPAN_MM);
    // The face's pixels, the male's columns left to right: the
    // female's right to left. Top row first.
    let mut samples = Vec::with_capacity(nx as usize * ny as usize);
    for row in 0..ny {
        let j = ny - 1 - row;
        for column in 0..nx {
            let i = nx - 1 - column;
            let c = grid.z_mm(i, j).map_or(range.1, |z| z + carved.leave_mm());
            let fraction = (1.0 - (c - range.0) / span_mm).clamp(0.0, 1.0);
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "held to 0..=65535 by the clamp"
            )]
            let sample = (fraction * 65535.0).round() as u16;
            samples.push(sample);
        }
    }
    let picture = PictureData::gray16(nx, ny, &samples)
        .ok_or_else(|| CamError::internal("the plug's face cannot be written as a picture"))?;
    let origin = grid.origin();
    let width_mm = f64::from(nx) * grid.cell_mm();
    let height_mm = f64::from(ny) * grid.cell_mm();
    // The grid's right edge, mirrored, is the face's left.
    let face_min = board.w(Point::new(origin.x + width_mm, origin.y));
    let face = InstanceId::new(FACE_ID);
    let model = ModelId::new(FACE_ID);
    male.models.push(Model {
        id: model.clone(),
        name: "Plug face".into(),
        source: None,
        shape: ModelShape::Heightmap(HeightmapModel {
            width_mm,
            height_mm,
            white_is_high: true,
            gamma: 1.0,
            smoothing_px: 0.0,
            value_range: None,
            picture: Arc::new(picture),
        }),
        seen_from: dc_project::Face::Top,
    });
    add_shape(
        &mut male,
        FACE_ID,
        Some(model),
        vec![Polyline::rect(Point::new(0.0, 0.0), width_mm, height_mm)],
        Transform::translate(face_min.x, face_min.y),
        Some((thickness_mm - span_mm, thickness_mm)),
    );
    let outlines: Vec<Polyline> = area_on_board
        .iter()
        .map(|r| r.outer().polyline().clone())
        .collect();
    add_shape(
        &mut male,
        AREA_ID,
        None,
        outlines,
        Transform::IDENTITY,
        None,
    );
    let index = male
        .operations
        .iter()
        .position(|o| o.id() == &op.id)
        .ok_or_else(|| CamError::UnknownOperation { op: op.id.clone() })?;
    let names_a_model = |targets: &[InstanceId]| targets.iter().any(|t| surface.models.contains(t));
    let within = Boundary::Shapes {
        within: vec![InstanceId::new(AREA_ID)],
        keep_out: Vec::new(),
    };
    let mut copies = Vec::new();
    for (k, o) in male.operations.iter_mut().enumerate() {
        match o {
            Operation::SurfaceRough(r)
                if k < index && r.enabled && r.face == op.face && names_a_model(&r.targets) =>
            {
                r.targets = vec![face.clone()];
                r.boundary = within.clone();
                copies.push(r.id.clone());
            }
            Operation::SurfaceFinish(f)
                if k < index && f.enabled && f.face == op.face && names_a_model(&f.targets) =>
            {
                f.targets = vec![face.clone()];
                f.boundary = within.clone();
                copies.push(f.id.clone());
            }
            Operation::Inlay(inlay) if inlay.id == op.id => {
                if let Some(s) = inlay.surface.as_mut() {
                    s.models = vec![face.clone()];
                }
            }
            _ => {}
        }
    }
    Ok(Male {
        project: male,
        board,
        transform,
        carved,
        area,
        face,
        k_mm,
        c_range_mm: range,
        needed_thickness_mm,
        copies,
    })
}

/// What the male of an Inlay on the model's surface needs, worked out
/// without its board's thickness ([`needs_of`]).
#[derive(Debug, Clone)]
pub struct MaleNeeds {
    /// The male board, its size worked out where unset.
    pub board: SurfaceMale,
    /// The lowest and highest of the carved surface over the male's
    /// area, mm.
    pub c_range_mm: (f64, f64),
    /// The least thickness of the male board, mm: `Raise + (D − G) + P`
    /// and the carved surface's rise over the area.
    pub needed_thickness_mm: f64,
}

/// What the male of Inlay `op` on the model's surface in `project`
/// needs (capability 209), whether or not its board's thickness is set:
/// what the window says under the Inlay's surface group.
///
/// # Errors
///
/// As [`male_of`], but for the board's thickness.
pub fn needs_of(project: &Project, op: &InlayOp) -> Result<MaleNeeds, CamError> {
    let planned = planned(project, op)?;
    Ok(MaleNeeds {
        board: planned.board,
        c_range_mm: planned.range,
        needed_thickness_mm: planned.needed_thickness_mm,
    })
}

/// The male of an Inlay on the surface up to its face: [`male_of`]'s
/// first half, which no thickness of its board plays a part in.
struct Planned<'p> {
    surface: &'p InlaySurface,
    board: SurfaceMale,
    male: Project,
    transform: Transform,
    area_on_board: Vec<Region>,
    area: Vec<Region>,
    carved: CarvedSurface,
    range: (f64, f64),
    needed_thickness_mm: f64,
}

/// [`Planned`] of Inlay `op` in `project`. With no male thickness set,
/// the male's plan is read on a board as thick as the stock.
fn planned<'p>(project: &Project, op: &'p InlayOp) -> Result<Planned<'p>, CamError> {
    let surface = op
        .surface
        .as_ref()
        .ok_or_else(|| CamError::internal("a male on the surface of an Inlay that is on none"))?;
    let finish = finish_of(project, &op.id, &surface.models)?;
    let (depth_mm, glue_gap_mm, plug_depth_mm) = crate::inlay::depths_mm(project, op, Board::Male)?;
    let board = dc_project::surface_male(project, op).ok_or_else(|| {
        CamError::internal("the male's board on the surface cannot be worked out")
    })?;
    let small = |set: Option<f64>, needed: f64| set.is_some_and(|s| s + EPS_MM < needed);
    if small(op.male_board.width_mm, board.needed_width_mm)
        || small(op.male_board.height_mm, board.needed_height_mm)
    {
        return Err(CamError::InlayMaleBoardSmall {
            op: op.id.clone(),
            needed_x_mm: board.needed_width_mm,
            needed_y_mm: board.needed_height_mm,
            board_x_mm: board.board.width_mm,
            board_y_mm: board.board.height_mm,
        });
    }
    // The male board's project, without the relief's models: the face
    // stands for them there, and nothing else on the board is a model
    // the copies would keep clear of.
    let mut male = project.on_male_board(op);
    if male.stock.thickness_mm.is_none() {
        male.stock.thickness_mm = project.stock.thickness_mm;
    }
    let modelled: Vec<InstanceId> = male
        .instances
        .iter()
        .filter(|i| {
            male.definitions
                .get(&i.definition)
                .is_some_and(|d| d.model.is_some())
        })
        .map(|i| i.id.clone())
        .collect();
    male.instances.retain(|i| !modelled.contains(&i.id));
    // The area: the male's band, as its own carve has it, grown by the
    // Surface margin, on the male board; and through `W⁻¹` on the stock.
    // Made on the board, where the design stands in the same place
    // wherever it is on the stock (capability 209).
    let transform = Transform::mirror_x_about(board.axis_x_mm)
        .then(Transform::translate(board.shift_mm.0, board.shift_mm.1));
    let mut ignored = Vec::new();
    let on_board = crate::inlay::side_on_board(&male, op, Board::Male, &mut ignored)?;
    let area_on_board = crate::vcarve::grown(&on_board.band_edge, board.surface_margin_mm)?;
    let back = transform
        .inverse()
        .ok_or_else(|| CamError::internal("the male's transform cannot be undone"))?;
    let area = placed_regions(&area_on_board, back)?;
    // The grid's box from the board's own arithmetic, not the offset
    // outlines', so that moving the design and the models together moves
    // it by whole cells (capability 209).
    let reach = Rect {
        min: Point::new(
            board.area_box.min.x - 2.0 * FINE_CELL_MM,
            board.area_box.min.y - 2.0 * FINE_CELL_MM,
        ),
        max: Point::new(
            board.area_box.max.x + 2.0 * FINE_CELL_MM,
            board.area_box.max.y + 2.0 * FINE_CELL_MM,
        ),
    };
    let carved = CarvedSurface::over(&Surface::of_finish(project, finish)?, finish, reach)?;
    let grid = carved.grid();
    let (nx, ny) = (grid.nx(), grid.ny());
    let mut range = (f64::INFINITY, f64::NEG_INFINITY);
    let in_area = super::cells_inside(grid, &area);
    for j in 0..ny {
        for i in 0..nx {
            if !in_area
                .get(j as usize * nx as usize + i as usize)
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            if let Some(z) = grid.z_mm(i, j) {
                let z = z + carved.leave_mm();
                range = (range.0.min(z), range.1.max(z));
            }
        }
    }
    if !(range.0.is_finite() && range.1.is_finite()) {
        return Err(CamError::internal(
            "the carved surface has no height over the area",
        ));
    }
    let rise_mm = range.1 - range.0;
    let needed_thickness_mm = surface.raise_mm + (depth_mm - glue_gap_mm) + plug_depth_mm + rise_mm;
    Ok(Planned {
        surface,
        board,
        male,
        transform,
        area_on_board,
        area,
        carved,
        range,
        needed_thickness_mm,
    })
}

/// The plug's footprint on the stock of Inlay `op` on the model's
/// surface in `project` (capabilities 211, 212): the male's band edge,
/// where its cut-out frees it, taken back through `W⁻¹`. After the
/// glue-up the stock is solid to its top over it (S34). Read on the male
/// board as [`male_of`] reads it, so it is the band the male is cut to
/// wherever the design is on the stock.
///
/// The footprint is plan only: no Z plays a part in it, so it needs no
/// male board thickness. With none set it is read on a board as thick as
/// the stock, and the female (and its flush-up) exports alone; the male's
/// own programs still refuse a board with no thickness.
///
/// # Errors
///
/// What the Inlay's values and the geometry refuse, and
/// [`CamError::Internal`] when the male's board cannot be worked out.
pub fn footprint_of(project: &Project, op: &InlayOp) -> Result<Vec<Region>, CamError> {
    let board = dc_project::surface_male(project, op).ok_or_else(|| {
        CamError::internal("the male's board on the surface cannot be worked out")
    })?;
    let transform = Transform::mirror_x_about(board.axis_x_mm)
        .then(Transform::translate(board.shift_mm.0, board.shift_mm.1));
    let back = transform
        .inverse()
        .ok_or_else(|| CamError::internal("the male's transform cannot be undone"))?;
    let mut male = project.on_male_board(op);
    if male.stock.thickness_mm.is_none() {
        male.stock.thickness_mm = project.stock.thickness_mm;
    }
    let mut ignored = Vec::new();
    let on_board = crate::inlay::side_on_board(&male, op, Board::Male, &mut ignored)?;
    placed_regions(&on_board.band_edge, back)
}

/// `regions` placed by `transform`, nested again (a mirror reverses
/// their winding).
pub(super) fn placed_regions(
    regions: &[Region],
    transform: Transform,
) -> Result<Vec<Region>, CamError> {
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
pub(super) fn add_shape(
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
