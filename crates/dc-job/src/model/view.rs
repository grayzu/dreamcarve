// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/import/stl.ts (renderImportedMeshTopViewToDataUrl)

//! Seeing a model (`docs/specs/phase-7/design.md`, "Algorithms → Seeing
//! a model"; functional spec, capability 133): the picture the 2D
//! Viewport draws of one ([`top_view`]), and a placed model's heights on
//! a grid of the board ([`world_heights`]), which is what the Simulate
//! step keeps and shows.
//!
//! The picture of a mesh is its view from straight above, shaded as if
//! lit from the upper left. Upstream paints each triangle flat into a
//! canvas with a depth buffer; here the model is sampled once into a
//! [`HeightGrid`], which is the highest the mesh reaches over each
//! pixel, and a pixel is shaded from the slope between its neighbours
//! with upstream's three weights. Upstream is Y-down and its light comes
//! from the lesser X and the lesser Y, the screen's upper left; here Y
//! is up (ADR-0001), so the same light comes from the lesser X and the
//! **greater** Y. The colour is not baked in as upstream bakes it: the
//! picture carries each pixel's height beside its shade, and the theme
//! tints it when it is drawn.
//!
//! A heightmap's picture is its own: its brightness as the model reads
//! it, smoothed and curved, white where the picture is white whichever
//! end is the high one.

use dc_geometry::{HeightGrid, MAX_COORDINATE_MM, Point, Rect};
use dc_project::{Grayscale, HeightSamples, InstanceId, Model, ModelShape, Project};

use super::{heights_of, placed_model};
use crate::error::JobError;

/// The longest side of a model's picture, pixels (upstream's
/// `MAX_TOP_VIEW_PX`).
pub const TOP_VIEW_MAX_PX: u32 = 1024;

/// How much larger than the exact size a pixel is made, as a fraction:
/// far under anything seen, and over the rounding of a division.
const CELL_SLACK: f64 = 1e-12;

/// A shade's floor, its part from facing up, and its part from facing
/// the light: upstream's `0.35 + 0.45·top + 0.2·side`, held to
/// [`SHADE_MIN`] and 1.
const SHADE_BASE: f64 = 0.35;
const SHADE_TOP: f64 = 0.45;
const SHADE_SIDE: f64 = 0.2;
/// The darkest a lit pixel is.
const SHADE_MIN: f64 = 0.18;
/// Where the light comes from: upstream's `(−0.35, −0.45, 0.82)` with Y
/// turned up, so it still falls from the screen's upper left.
const LIGHT: [f64; 3] = [-0.35, 0.45, 0.82];

/// The picture of a model from above (capability 133).
#[derive(Debug, Clone, PartialEq)]
pub struct TopView {
    /// The rectangle of definition space the picture covers, mm, Y-up:
    /// its top row lies along `plan.max.y`.
    pub plan: Rect,
    /// How brightly each pixel is lit, 0 to 255, top row first. A
    /// heightmap's is its picture.
    pub shade: Grayscale,
    /// Each pixel's height for a mesh, as large as `shade`: 0 where the
    /// model has no surface, else 1 at its lowest to 255 at its highest.
    /// `None` for a heightmap, whose picture is drawn as it is.
    pub heights: Option<Grayscale>,
}

/// The picture of `model` from above, its longer side at most
/// `longest_px` pixels and at most [`TOP_VIEW_MAX_PX`].
///
/// It reads the whole model, so a shell calls it off its UI thread and
/// keeps the result by [`Model::key`].
///
/// # Errors
///
/// [`JobError::Model`] when the model cannot be read, and
/// [`JobError::ModelOutOfRange`] when a mesh has no extent in plan or
/// reaches past the coordinate limit.
pub fn top_view(model: &Model, longest_px: u32) -> Result<TopView, JobError> {
    let longest_px = longest_px.clamp(1, TOP_VIEW_MAX_PX);
    match &model.shape {
        ModelShape::Mesh(_) => mesh_view(model, longest_px).map(|standing| standing.view),
        ModelShape::Heightmap(_) => {
            let samples = model.local_heights()?.ok_or_else(|| JobError::ModelKind {
                name: model.name.clone(),
                wanted: "heightmap",
            })?;
            let white_is_high = match &model.shape {
                ModelShape::Heightmap(heightmap) => heightmap.white_is_high,
                ModelShape::Mesh(_) | ModelShape::Contour(_) => true,
            };
            Ok(heightmap_view(&samples, white_is_high, longest_px))
        }
        ModelShape::Contour(contour) => {
            let terraces = model.local_terraces()?.ok_or_else(|| JobError::ModelKind {
                name: model.name.clone(),
                wanted: "contour heightmap",
            })?;
            Ok(contour_view(
                &terraces,
                contour.width_mm,
                contour.height_mm,
                longest_px,
            ))
        }
    }
}

/// A contour heightmap's picture from above: its page, each pixel its
/// height at the pixel's middle, white the highest, as a picture's
/// shade is.
fn contour_view(
    terraces: &dc_geometry::terrace::Terraces,
    width_mm: f64,
    height_mm: f64,
    longest_px: u32,
) -> TopView {
    let longest_mm = width_mm.max(height_mm).max(f64::MIN_POSITIVE);
    let px_mm = longest_mm / f64::from(longest_px.max(1));
    let side = |mm: f64| -> u32 {
        // At most `longest_px` before the cast.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 1..=longest_px first"
        )]
        let px = (mm / px_mm).ceil().clamp(1.0, f64::from(longest_px.max(1))) as u32;
        px
    };
    let (out_w, out_h) = (side(width_mm), side(height_mm));
    let mut bytes = Vec::with_capacity(out_w as usize * out_h as usize);
    for row in 0..out_h {
        // The top row first, at the highest Y.
        let y = height_mm - (f64::from(row) + 0.5) * height_mm / f64::from(out_h);
        for column in 0..out_w {
            let x = (f64::from(column) + 0.5) * width_mm / f64::from(out_w);
            bytes.push(byte(terraces.height_at(Point::new(x, y))));
        }
    }
    TopView {
        plan: Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(width_mm, height_mm),
        },
        shade: Grayscale {
            width_px: out_w,
            height_px: out_h,
            bytes,
        },
        heights: None,
    }
}

/// A mesh as it stands, seen once: what the model sheet shows of it
/// before it is added (capabilities 128, 129 and 134).
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    /// Its picture from above.
    pub view: TopView,
    /// Its size along X, Y and Z as it stands, mm.
    pub size_mm: [f64; 3],
    /// Whether parts of it are hidden from above
    /// ([`dc_geometry::TriMesh::has_overhang`]): they will be cut as
    /// walls.
    pub overhang: bool,
}

/// The mesh `model` as it stands, with its picture's longer side at
/// most `longest_px` pixels: [`top_view`] with the size and the
/// overhangs, read from the model once.
///
/// # Errors
///
/// As [`top_view`], and [`JobError::ModelKind`] for a heightmap.
pub fn standing(model: &Model, longest_px: u32) -> Result<Standing, JobError> {
    mesh_view(model, longest_px.clamp(1, TOP_VIEW_MAX_PX))
}

/// A byte from a fraction of 0 to 1.
fn byte(fraction: f64) -> u8 {
    // Clamped to 0..=255 before the cast.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=255"
    )]
    let value = (fraction.clamp(0.0, 1.0) * 255.0).round() as u8;
    value
}

/// A heightmap's picture: every `step`-th sample, so no side is over
/// `longest_px`, as bright as the picture is there.
fn heightmap_view(samples: &HeightSamples, white_is_high: bool, longest_px: u32) -> TopView {
    let (width_px, height_px) = (samples.width_px.max(1), samples.height_px.max(1));
    let step = width_px.max(height_px).div_ceil(longest_px).max(1);
    let (out_w, out_h) = (width_px.div_ceil(step), height_px.div_ceil(step));
    let mut bytes = Vec::with_capacity(out_w as usize * out_h as usize);
    for row in 0..out_h {
        for column in 0..out_w {
            let height = samples.sample(column * step, row * step).unwrap_or(0.0);
            bytes.push(byte(if white_is_high { height } else { 1.0 - height }));
        }
    }
    TopView {
        plan: Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(samples.width_mm, samples.height_mm),
        },
        shade: Grayscale {
            width_px: out_w,
            height_px: out_h,
            bytes,
        },
        heights: None,
    }
}

/// A mesh's picture, with its size and whether it overhangs.
fn mesh_view(model: &Model, longest_px: u32) -> Result<Standing, JobError> {
    let out_of_range = || JobError::ModelOutOfRange {
        name: model.name.clone(),
        limit_mm: MAX_COORDINATE_MM,
    };
    let mesh = model.local_mesh()?.ok_or_else(|| JobError::ModelKind {
        name: model.name.clone(),
        wanted: "mesh",
    })?;
    let bounds = mesh.bounds();
    let plan = bounds.plan();
    let longest_mm = plan.width_mm().max(plan.height_mm());
    if !(longest_mm.is_finite() && longest_mm > 0.0) {
        return Err(out_of_range());
    }
    // A hair over the exact size, so that rounding never makes the
    // longer side one pixel more than was asked for.
    let cell_mm = longest_mm / f64::from(longest_px) * (1.0 + CELL_SLACK);
    let grid = HeightGrid::of_mesh(&mesh, plan, cell_mm).map_err(|_| out_of_range())?;
    let (nx, ny) = (grid.nx(), grid.ny());
    let height_mm = bounds.height_mm();
    let low_mm = bounds.min.z;

    // A pixel's height, or its own where a neighbour has none: the
    // slope at the model's edge is then taken from the side it has.
    let z_at = |i: i64, j: i64, own: f64| {
        u32::try_from(i)
            .ok()
            .zip(u32::try_from(j).ok())
            .and_then(|(i, j)| grid.z_mm(i, j))
            .unwrap_or(own)
    };
    let cells = nx as usize * ny as usize;
    let mut shade = vec![0_u8; cells];
    let mut heights = vec![0_u8; cells];
    // The picture's top row is the grid's last: the highest Y.
    for row in 0..ny {
        let j = ny - 1 - row;
        for i in 0..nx {
            let Some(z_mm) = grid.z_mm(i, j) else {
                continue;
            };
            let (i_, j_) = (i64::from(i), i64::from(j));
            let dz_dx = (z_at(i_ + 1, j_, z_mm) - z_at(i_ - 1, j_, z_mm)) / (2.0 * cell_mm);
            let dz_dy = (z_at(i_, j_ + 1, z_mm) - z_at(i_, j_ - 1, z_mm)) / (2.0 * cell_mm);
            // The surface's normal, up: (−∂z/∂x, −∂z/∂y, 1), unit length.
            let length = (dz_dx * dz_dx + dz_dy * dz_dy + 1.0).sqrt();
            let normal = [-dz_dx / length, -dz_dy / length, 1.0 / length];
            let top = normal[2].max(0.0);
            let side = normal
                .iter()
                .zip(LIGHT)
                .map(|(n, l)| n * l)
                .sum::<f64>()
                .max(0.0);
            let lit = (SHADE_BASE + SHADE_TOP * top + SHADE_SIDE * side).clamp(SHADE_MIN, 1.0);
            let at = row as usize * nx as usize + i as usize;
            if let (Some(shade), Some(height)) = (shade.get_mut(at), heights.get_mut(at)) {
                *shade = byte(lit);
                let fraction = if height_mm > 0.0 {
                    (z_mm - low_mm) / height_mm
                } else {
                    1.0
                };
                // 0 says "no surface": the lowest point is 1.
                *height = 1 + byte(fraction.clamp(0.0, 1.0) * 254.0 / 255.0).min(254);
            }
        }
    }
    spread_shade(&mut shade, &heights, nx as usize, ny as usize);
    let covered = Rect {
        min: grid.origin(),
        max: Point::new(
            grid.origin().x + f64::from(nx) * cell_mm,
            grid.origin().y + f64::from(ny) * cell_mm,
        ),
    };
    let picture = |bytes| Grayscale {
        width_px: nx,
        height_px: ny,
        bytes,
    };
    Ok(Standing {
        view: TopView {
            plan: covered,
            shade: picture(shade),
            heights: Some(picture(heights)),
        },
        size_mm: [plan.width_mm(), plan.height_mm(), height_mm],
        overhang: mesh.has_overhang(),
    })
}

/// Gives each pixel with no surface that touches one with a surface that
/// neighbour's shade, so that a renderer blending between pixels at the
/// model's edge blends the model's own brightness and not black. The
/// heights are not spread: they still say where the model ends.
fn spread_shade(shade: &mut [u8], heights: &[u8], nx: usize, ny: usize) {
    let lit: Vec<u8> = shade.to_vec();
    for row in 0..ny {
        for column in 0..nx {
            let at = row * nx + column;
            if heights.get(at).copied().unwrap_or(0) != 0 {
                continue;
            }
            let mut brightest = 0;
            for (dr, dc) in [(-1_i64, 0_i64), (1, 0), (0, -1), (0, 1)] {
                let (Ok(r), Ok(c)) = (
                    usize::try_from(row as i64 + dr),
                    usize::try_from(column as i64 + dc),
                ) else {
                    continue;
                };
                if r >= ny || c >= nx {
                    continue;
                }
                let near = r * nx + c;
                if heights.get(near).copied().unwrap_or(0) != 0 {
                    brightest = brightest.max(lit.get(near).copied().unwrap_or(0));
                }
            }
            if let Some(slot) = shade.get_mut(at) {
                *slot = brightest;
            }
        }
    }
}

/// The heights of the model the instance `instance` places, where the
/// project puts it: millimetres above the stock's bottom, on a grid of
/// cells `cell_mm` wide over `area` of the board. A cell holds the
/// highest a mesh reaches over it ([`HeightGrid::of_mesh`]); a
/// heightmap's cell holds its height at the cell's middle. A cell the
/// model does not stand over has no height.
///
/// This is the world-space model for the eye and for the design
/// surface. The operations build their own in `dc_cam::surface`, which
/// this crate sits above.
///
/// # Errors
///
/// As [`super::placement`], and [`JobError::ModelOutOfRange`] when the
/// grid cannot be made: a cell that is no size, or more cells than a
/// grid may have.
pub fn world_heights(
    project: &Project,
    instance: &InstanceId,
    area: Rect,
    cell_mm: f64,
) -> Result<HeightGrid, JobError> {
    heights_over(project, instance, area, cell_mm, false)
}

/// [`world_heights`] with a heightmap's surface continued flat beyond
/// its rectangle at its edge's height (the maintainer's decision of
/// 2026-12-02): each cell off the footprint takes the height of the
/// nearest point of the footprint to its middle
/// ([`dc_project::HeightSamples::at_nearest`], the rule
/// `dc_cam::surface` cuts by), so every cell of `area` has a height. A
/// mesh's is [`world_heights`]': its outline is where its material
/// ends. What the simulation keeps beside a heightmap.
///
/// # Errors
///
/// As [`world_heights`].
pub fn world_surface(
    project: &Project,
    instance: &InstanceId,
    area: Rect,
    cell_mm: f64,
) -> Result<HeightGrid, JobError> {
    heights_over(project, instance, area, cell_mm, true)
}

/// [`world_heights`], and with `continued` [`world_surface`].
fn heights_over(
    project: &Project,
    instance: &InstanceId,
    area: Rect,
    cell_mm: f64,
    continued: bool,
) -> Result<HeightGrid, JobError> {
    let (placed, model) = placed_model(project, instance)?;
    let out_of_range = || JobError::ModelOutOfRange {
        name: model.name.clone(),
        limit_mm: MAX_COORDINATE_MM,
    };
    if let Some(mesh) = super::world_mesh(project, instance)? {
        return HeightGrid::of_mesh(&mesh, area, cell_mm).map_err(|_| out_of_range());
    }
    if let Some(local) = model.local_terraces()? {
        // A contour heightmap: its terraces, placed, asked at each
        // cell's middle; beyond its footprint, the Rest when continued.
        let (top_mm, bottom_mm) = heights_of(placed)?;
        let span_mm = top_mm - bottom_mm;
        let terraces = local
            .placed(placed.transform, |f| bottom_mm + f * span_mm)
            .map_err(|_| out_of_range())?;
        return HeightGrid::from_fn(area, cell_mm, |cell| {
            let middle = Point::new(
                f64::midpoint(cell.min.x, cell.max.x),
                f64::midpoint(cell.min.y, cell.max.y),
            );
            (continued || terraces.on_footprint(middle)).then(|| terraces.height_at(middle))
        })
        .map_err(|_| out_of_range());
    }
    let samples = model.local_heights()?.ok_or_else(|| JobError::ModelKind {
        name: model.name.clone(),
        wanted: "heightmap",
    })?;
    let (top_mm, bottom_mm) = heights_of(placed)?;
    // A transform that cannot be turned back places nothing.
    let Some(back) = placed.transform.inverse() else {
        return HeightGrid::from_fn(area, cell_mm, |_| None).map_err(|_| out_of_range());
    };
    HeightGrid::from_fn(area, cell_mm, |cell| {
        let middle = Point::new(
            f64::midpoint(cell.min.x, cell.max.x),
            f64::midpoint(cell.min.y, cell.max.y),
        );
        let local = back.apply(middle);
        let fraction = if continued {
            samples.at_nearest(local)?
        } else {
            samples.at(local)?
        };
        Some(bottom_mm + fraction * (top_mm - bottom_mm))
    })
    .map_err(|_| out_of_range())
}

/// Whether `mesh` has holes in its skin (functional spec, capability
/// 134): an edge that only one triangle has. Two corners are one when
/// their numbers are, so a file that writes each triangle's corners
/// anew, as an STL does, is closed when its triangles meet.
///
/// A mesh with holes still imports: the operations work from its height
/// seen from above. The sheet says so before it is added.
#[must_use]
pub fn is_open(mesh: &dc_import::model::RawMesh) -> bool {
    use std::collections::HashMap;
    type Corner = [u32; 3];
    let positions = mesh.positions();
    let corner = |index: u32| -> Option<Corner> {
        let [x, y, z] = *positions.get(usize::try_from(index).ok()?)?;
        // Negative zero is zero: the two are one place.
        Some([
            (x + 0.0).to_bits(),
            (y + 0.0).to_bits(),
            (z + 0.0).to_bits(),
        ])
    };
    let mut sides: HashMap<(Corner, Corner), u32> = HashMap::new();
    for triangle in mesh.triangles() {
        let [Some(a), Some(b), Some(c)] = triangle.map(corner) else {
            return true;
        };
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let side = if from <= to { (from, to) } else { (to, from) };
            *sides.entry(side).or_insert(0) += 1;
        }
    }
    sides.values().any(|count| *count == 1)
}
