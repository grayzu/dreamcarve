// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/simulation/gpuMesh.ts
//   src/engine/simulation/instancedBoundary.ts

//! The Simulate step's renderer (`docs/specs/phase-6/design.md`, "The
//! renderer"): the simulated stock, drawn off screen with a depth buffer
//! into a texture egui shows as the Viewport's picture.
//!
//! From upstream: the heights live in a texture and the geometry is made
//! in the vertex stage, a row of cells at a time by instance, so cutting
//! writes texels and never rebuilds a mesh; only the cells that changed
//! are written. Changed: there are no vertex or index buffers at all, a
//! cell's corner coming from the vertex's number; whether an edge is a
//! step, and each cell's slope, are textures the app computes
//! (`dc_app::sim::Shading`); the picture is drawn only when something it
//! shows has changed, and egui lays the same texture down on every other
//! frame.
//!
//! The 2D Viewport's pipelines and egui's pass have no depth buffer and
//! keep none: this renderer owns its target, 4× multisampled and
//! resolved, and submits its own commands. The target is `Rgba8Unorm`
//! holding sRGB-encoded colours, which is what egui expects of a texture
//! it samples (it reads one as "not sRGB-aware"); `stock.wgsl` lights in
//! the theme's encoded colours and writes them as they are.
//!
//! Stock opacity (capability 117a) is DreamCarve's own: below 100 % the
//! stock is drawn last, a depth pass and then a colour pass that lays
//! only the nearest surface over the bed, the lines and the tool, blended
//! by the opacity ([`plan`]). At 100 % the draws are the ones they were.
//!
//! A model is drawn as its own triangles (phase 7, capability 133;
//! ADR-0003's amendment of 2026-12-06), underside and overhangs with
//! them, in the same pass and against the same depth buffer: a vertex
//! buffer a model ([`StockRenderer::set_mesh`]), kept by the model's
//! key, and one small buffer of where each instance puts it
//! ([`StockRenderer::set_models`]), so copies share their triangles and
//! a move sends no triangle. Nothing is culled and a face is lit from
//! the side it is seen from, since a file's faces are not always wound
//! one way. The stock stays a heightfield.
//!
//! A wgpu object's debug label is an id (`sim.tops`), never words: the
//! string scan reads every literal as something a user might see.
//!
//! Geometry is `f64` up to here; `f32` appears only in the bytes written
//! to the GPU (`docs/rust-guidelines.md`, "Types").

use std::collections::HashMap;

use dc_app::sim::{Colouring, Shading, ToolMesh, ToolPart, normal_map};
use dc_app::view::DEPTH_STEPS;
use dc_geometry::{Affine3, TriMesh};
use dc_job::sim::{CellRect, GOUGE_FLAG, Heightfield, UNCUT_FLAG};
use eframe::egui::{self, Color32};
use eframe::egui_wgpu::{self, wgpu};

use crate::theme::{gamma, ramp_linear};

/// Samples a pixel of the target.
const SAMPLES: u32 = 4;
/// The target egui samples: plain, holding encoded colours, as its own
/// textures are.
const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// `Globals` of `stock.wgsl`: a matrix, then eight rows of four.
const GLOBALS_BYTES: usize = 64 + 8 * 16;
/// The classes texture's bit for a cell of uncut material; the two below
/// it are `dc_app::sim::shade`'s.
const UNCUT_BIT: u8 = 4;
/// Its bit for a gouged cell (phase 7, capability 152).
const GOUGE_BIT: u8 = 8;
/// The fewest run colours the table holds.
const MIN_RUN_COLOURS: usize = 64;
/// `Overlay` of `overlay.wgsl`: a matrix, then seven rows of four.
const OVERLAY_BYTES: usize = 64 + 7 * 16;
/// A corner of a model's triangle: a place and its face's direction.
const MODEL_VERTEX_BYTES: usize = 24;
/// Where an instance puts a model: a matrix's four columns, then the
/// three columns of the map of its faces' directions.
const PLACED_BYTES: usize = 4 * 16 + 3 * 12;
/// The most bytes of models' triangles kept on the GPU at once: 1 GiB,
/// which is nearly fifteen million triangles, seven models of the
/// largest size a file may have (`dc_geometry::MAX_TRIANGLES`).
const MODELS_BYTES_MOST: u64 = 1 << 30;
/// How far toward the eye a model is drawn while the stock is drawn with
/// it, in cells of the stock's grid. The stock is a grid of flat cells
/// and the model is its own triangles, so where a cut has reached the
/// model the two lie within a cell of each other and neither would win
/// cleanly; stock that stands no more than this proud of the model is
/// drawn as the model.
pub const MODEL_PROUD_CELLS: f32 = 1.5;
/// A corner of the tool's mesh: a place, a normal and its part.
const TOOL_VERTEX_BYTES: usize = 28;
/// A line: its two ends and its colour.
const LINE_BYTES: usize = 40;
/// A dashed line's dash and its gap, logical px: the 2D Viewport's
/// rapids'.
const DASH_PT: (f32, f32) = (5.0, 4.0);

/// What the picture is drawn with: the theme's colours and the step's
/// display choices. A change to it is a reason to draw again.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// Behind everything: the Viewport card's own colour.
    pub background: Color32,
    /// Material no run has cut.
    pub stock: Color32,
    /// The bed under the stock; `None` while it is not shown.
    pub bed: Option<Color32>,
    /// What colours a cut cell.
    pub colouring: Colouring,
    /// A colour a run, by the run's place in the plan: its operation's.
    pub runs: Vec<Color32>,
    /// The depth ramp's five stops, shallow to deep.
    pub ramp: [Color32; 5],
    /// The tint of uncut material; `None` while it is not shown.
    pub uncut: Option<Color32>,
    /// The tint of a gouge, its alpha how much of it is mixed over the
    /// cell; `None` while gouges are not shown.
    pub gouge: Option<Color32>,
    /// The tool's cutting part and its shank.
    pub tool: (Color32, Color32),
    /// How opaque the stock is, percent, 10 to 100 (capability 117a).
    pub stock_opacity_percent: u32,
    /// The models' colour; `None` while they are not shown.
    pub model: Option<Color32>,
    /// Whether the stock is drawn: not while nothing is cut and the
    /// models are what there is to see, nor for a model on its own.
    pub stock_drawn: bool,
}

/// How a pass draws the stock's tops and walls (`design.md`, "The
/// renderer", Stock opacity).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StockPass {
    /// Solid, as at 100 %: colour and depth written, `Less`.
    Opaque,
    /// The veil's first pass: depth alone, `Less`.
    Depth,
    /// The veil's second pass: the nearest surface, `Equal`, blended by
    /// the opacity.
    Veil,
}

/// One draw of a picture, in the order [`plan`] gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Draw {
    /// The bed under the stock.
    Bed,
    /// The models' own triangles.
    Models,
    /// The stock's tops and walls, and its underside for an eye under
    /// the bed.
    Stock(StockPass),
    /// The toolpath, its rapids and the origin's axes.
    Lines,
    /// The tool.
    Tool,
}

/// The draws of a picture with `look`, in order, for an eye that is
/// `below` the bed or not. The bed is not drawn from under it, where it
/// would hide everything. The models are solid and come before the
/// stock, so an opaque stock hides what it covers of them and a veil is
/// laid over them, as over the lines and the tool.
fn plan(look: &Look, below: bool) -> Vec<Draw> {
    let mut draws = Vec::with_capacity(6);
    if look.bed.is_some() && !below {
        draws.push(Draw::Bed);
    }
    if look.model.is_some() {
        draws.push(Draw::Models);
    }
    let veiled = look.stock_opacity_percent < 100;
    if look.stock_drawn && !veiled {
        draws.push(Draw::Stock(StockPass::Opaque));
    }
    draws.extend([Draw::Lines, Draw::Tool]);
    if look.stock_drawn && veiled {
        draws.extend([Draw::Stock(StockPass::Depth), Draw::Stock(StockPass::Veil)]);
    }
    draws
}

/// The clip position's attribute: its first use in `stock.wgsl` is the
/// stock's `Varyings`, before the bed's.
const CLIP: &str = "@builtin(position)";

/// `stock.wgsl` for the veil's two passes, its clip position
/// `@invariant`, so both place every vertex alike and the second's
/// `Equal` finds the depth the first wrote. The solid stock keeps the
/// module as it is.
fn veil_source() -> String {
    include_str!("stock.wgsl").replacen(CLIP, &format!("@invariant {CLIP}"), 1)
}

/// The veil's blend: the stock's colour at the opacity over what is
/// behind it, in the encoded colours, as the light is worked; the alpha
/// keeps the target's 1, since egui would show the card through less.
const VEIL_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Constant,
        dst_factor: wgpu::BlendFactor::OneMinusConstant,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

/// The blend constant of `look`'s opacity.
fn veil_constant(look: &Look) -> wgpu::Color {
    let opacity = f64::from(look.stock_opacity_percent.min(100)) / 100.0;
    wgpu::Color {
        r: opacity,
        g: opacity,
        b: opacity,
        a: opacity,
    }
}

/// The stock's draws, with one pass's pipelines.
struct StockPipelines {
    tops: wgpu::RenderPipeline,
    walls_x: wgpu::RenderPipeline,
    walls_y: wgpu::RenderPipeline,
    /// Its underside: drawn for an eye under the bed, and always for a
    /// stock cut from both faces.
    bottom: wgpu::RenderPipeline,
    /// The underside's own walls, of a stock cut from both faces.
    under_walls_x: wgpu::RenderPipeline,
    under_walls_y: wgpu::RenderPipeline,
}

/// Where an instance puts a model's triangles, as the shader takes it:
/// narrowed here, at the renderer's edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Which triangles: the key they were sent under
    /// ([`StockRenderer::set_mesh`]).
    pub mesh: u64,
    /// The model's own space to the world, column by column.
    place: [[f32; 4]; 4],
    /// How a face's direction goes with it, column by column.
    directions: [[f32; 3]; 3],
}

impl Placed {
    /// The triangles sent as `mesh`, put where `place` says.
    #[must_use]
    pub fn of(mesh: u64, place: Affine3) -> Self {
        // The renderer's edge: the map is narrowed here.
        #[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
        let narrow = |v: f64| v as f32;
        let [x, y, z] = place.rows();
        let [nx, ny, nz] = normal_map(place);
        let column = |k: usize, w: f32| {
            let at = |row: [f64; 4]| narrow(row.get(k).copied().unwrap_or(0.0));
            [at(x), at(y), at(z), w]
        };
        let direction = |k: usize| {
            let at = |row: [f64; 3]| narrow(row.get(k).copied().unwrap_or(0.0));
            [at(nx), at(ny), at(nz)]
        };
        Self {
            mesh,
            place: [
                column(0, 0.0),
                column(1, 0.0),
                column(2, 0.0),
                column(3, 1.0),
            ],
            directions: [direction(0), direction(1), direction(2)],
        }
    }

    /// Its bytes, as `overlay.wgsl`'s `ModelPlace` reads them.
    fn bytes(&self, out: &mut Vec<u8>) {
        for v in self.place.iter().flatten() {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        for v in self.directions.iter().flatten() {
            out.extend_from_slice(&v.to_ne_bytes());
        }
    }
}

/// How many triangles a model may have to be sent to a device whose
/// largest buffer is `max_buffer` bytes, when `held` bytes of models'
/// triangles are on the GPU already: what one buffer holds, and no more
/// than [`MODELS_BYTES_MOST`] leaves.
fn triangles_that_fit(max_buffer: u64, held: u64) -> usize {
    let room = max_buffer.min(MODELS_BYTES_MOST.saturating_sub(held));
    usize::try_from(room / (3 * MODEL_VERTEX_BYTES) as u64).unwrap_or(usize::MAX)
}

/// A model's triangles as the mesh pass takes them, made away from the
/// GPU: on the window's thread for a small model, on a thread of its
/// own for a large one (`sim::mesh_worker`), and sent by
/// [`StockRenderer::set_mesh_vertices`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshVertices {
    bytes: Vec<u8>,
    /// How many triangles the mesh has, those of no area with them.
    triangles: usize,
}

impl MeshVertices {
    /// The vertices of `mesh`. It reads every triangle.
    #[must_use]
    pub fn of(mesh: &TriMesh) -> Self {
        Self {
            bytes: mesh_bytes(mesh),
            triangles: mesh.triangles().len(),
        }
    }
}

/// `mesh`'s triangles as the GPU takes them: three corners a triangle,
/// none shared, each a place and its face's direction, one long and
/// outward by the face's winding. A triangle of no area has no
/// direction and is left out.
fn mesh_bytes(mesh: &TriMesh) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(mesh.triangles().len() * 3 * MODEL_VERTEX_BYTES);
    for [a, b, c] in mesh.corners() {
        let (u, v) = (
            [b.x - a.x, b.y - a.y, b.z - a.z],
            [c.x - a.x, c.y - a.y, c.z - a.z],
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if !(length.is_finite() && length > 0.0) {
            continue;
        }
        for p in [a, b, c] {
            // The renderer's edge: the mesh is narrowed here.
            #[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
            let corner = [
                p.x as f32,
                p.y as f32,
                p.z as f32,
                (n[0] / length) as f32,
                (n[1] / length) as f32,
                (n[2] / length) as f32,
            ];
            for v in corner {
                bytes.extend_from_slice(&v.to_ne_bytes());
            }
        }
    }
    bytes
}

/// One line in the world, drawn over the stock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    /// Its ends, mm.
    pub a: [f32; 3],
    /// Its other end, mm.
    pub b: [f32; 3],
    /// Its colour.
    pub colour: Color32,
    /// Whether it is dashed: a rapid.
    pub dashed: bool,
}

/// One picture: where the camera is and how large the card is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    /// World to clip space, column by column.
    pub view_projection: [[f32; 4]; 4],
    /// Where the eye is, mm: a model's face is lit from the side it is
    /// seen from, and an eye under the bed sees the stock's underside.
    pub eye: [f32; 3],
    /// The card, physical pixels.
    pub size_px: [u32; 2],
    /// Where the tool's tip is, mm, while the tool is drawn.
    pub tool_tip: Option<[f32; 3]>,
    /// Whether the tool comes from below: the bottom side's, in a stock
    /// cut from both faces, drawn in project space with its tip up.
    pub tool_from_below: bool,
    /// Physical pixels a logical one: a line's width and its dashes
    /// follow it.
    pub pixels_per_point: f32,
}

/// The board drawn, as the shader takes it: narrowed here, at the
/// renderer's edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    /// A cell's side, mm.
    pub cell_mm: f32,
    /// The board's top, mm above its bottom.
    pub top_mm: f32,
    /// The board's extent along X, mm.
    pub width_mm: f32,
    /// The board's extent along Y, mm.
    pub height_mm: f32,
    /// The job's deepest cut, mm below the top: where the depth ramp
    /// ends.
    pub deepest_mm: f32,
    /// For a stock cut from both faces, the web under which a cell is
    /// open, mm ([`dc_job::sim::OPEN_MM`]): the underside sent with
    /// [`StockRenderer::upload_under`] is then drawn, and a cell where
    /// the faces meet is not. `None` for a stock cut from one face.
    pub open_mm: Option<f32>,
}

/// The underside of a stock cut from both faces, a cell of the top
/// face's grid a value (`dc_app::sim::Underside`): what
/// [`StockRenderer::upload_under`] sends.
#[derive(Debug, Clone, Copy)]
pub struct UnderCells<'a> {
    /// The grid's cells across and its rows: the top face's.
    pub cells: [u32; 2],
    /// The underside's height at each cell, project Z, mm.
    pub z_mm: &'a [f64],
    /// The bottom side's run that cut each cell, as its place among the
    /// bottom side's runs; `u16::MAX` where none did.
    pub owners: &'a [u16],
    /// Its steps and the gradients of the bottom face's own height.
    pub shading: &'a Shading,
    /// The bottom face's check flags, on these cells, where there are
    /// any.
    pub flags: Option<&'a [u8]>,
    /// The place in the whole plan of the bottom side's first run: what
    /// a cell's run is counted from, for its colour.
    pub first_run: u16,
}

/// Why a stock cannot be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderError {
    /// The grid has more cells along a side than the graphics device's
    /// largest texture.
    GridTooLarge {
        /// The grid's longer count of cells.
        cells: u32,
        /// The device's largest texture side.
        most: u32,
    },
    /// A model has more triangles than the graphics device has a buffer
    /// for, or the models together more than are kept at once.
    ModelTooLarge {
        /// The model's triangles.
        triangles: usize,
        /// The most that could be sent.
        most: usize,
    },
}

/// What each draw of a grid of `nx` by `ny` cells takes: its vertices,
/// then its instances. From upstream's `gpuMesh.ts` and
/// `instancedBoundary.ts`: a top a cell with no vertex shared between
/// cells, and a wall on every edge of the grid, the stock's own sides
/// among them. Six vertices make a quad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Draws {
    /// A row of tops, a row an instance.
    tops: (u32, u32),
    /// The edges between east–west neighbours in a row, a row an
    /// instance.
    walls_x: (u32, u32),
    /// The edges between north–south neighbours in a row of edges, a row
    /// of edges an instance.
    walls_y: (u32, u32),
}

impl Draws {
    const fn of(nx: u32, ny: u32) -> Self {
        Self {
            tops: (nx * 6, ny),
            walls_x: ((nx + 1) * 6, ny),
            walls_y: (nx * 6, ny + 1),
        }
    }
}

/// The bytes of one rectangle of cells, a texture each: what a change
/// to the stock sends to the GPU, and no more.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Patch {
    /// The rectangle's cells across and its rows.
    width: usize,
    rows: usize,
    /// `f32` heights, mm.
    heights: Vec<u8>,
    /// `u16` owners.
    owners: Vec<u8>,
    /// The step classes, with the check's flag.
    classes: Vec<u8>,
    /// Two `f32`s a cell.
    gradients: Vec<u8>,
}

impl Patch {
    /// The cells of `rect`, row by row. `None` for an empty rectangle,
    /// or when `shading` is not of `field`'s grid.
    fn of(
        field: &Heightfield,
        shading: &Shading,
        flags: Option<&[u8]>,
        rect: CellRect,
    ) -> Option<Self> {
        if rect.i0 >= rect.i1 || rect.j0 >= rect.j1 {
            return None;
        }
        let (width, rows) = ((rect.i1 - rect.i0) as usize, (rect.j1 - rect.j0) as usize);
        let cells = width * rows;
        let mut patch = Self {
            width,
            rows,
            heights: Vec::with_capacity(cells * 4),
            owners: Vec::with_capacity(cells * 2),
            classes: Vec::with_capacity(cells),
            gradients: Vec::with_capacity(cells * 8),
        };
        let stride = field.grid().nx() as usize;
        for j in rect.j0 as usize..rect.j1 as usize {
            let row = j * stride + rect.i0 as usize..j * stride + rect.i1 as usize;
            for z_mm in field.heights().get(row.clone()).unwrap_or(&[]) {
                // The renderer's edge: a height is narrowed here.
                #[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
                patch
                    .heights
                    .extend_from_slice(&(*z_mm as f32).to_ne_bytes());
            }
            for owner in field.owners().get(row.clone()).unwrap_or(&[]) {
                patch.owners.extend_from_slice(&owner.to_ne_bytes());
            }
            let class = shading.classes.get(row.clone()).unwrap_or(&[]);
            let flag = flags.and_then(|f| f.get(row.clone()));
            for (k, class) in class.iter().enumerate() {
                let flag = flag.and_then(|f| f.get(k)).copied().unwrap_or(0);
                let uncut = if flag & UNCUT_FLAG != 0 { UNCUT_BIT } else { 0 };
                let gouge = if flag & GOUGE_FLAG != 0 { GOUGE_BIT } else { 0 };
                patch.classes.push(class | uncut | gouge);
            }
            for [dx, dy] in shading.gradients.get(row).unwrap_or(&[]) {
                patch.gradients.extend_from_slice(&dx.to_ne_bytes());
                patch.gradients.extend_from_slice(&dy.to_ne_bytes());
            }
        }
        let whole = patch.heights.len() == cells * 4
            && patch.owners.len() == cells * 2
            && patch.classes.len() == cells
            && patch.gradients.len() == cells * 8;
        whole.then_some(patch)
    }
}

impl Patch {
    /// The cells of `rect` of an underside, row by row: its heights
    /// narrowed, each cut cell's run counted from `under.first_run`,
    /// its step classes with the bottom face's check flags, its
    /// gradients. `None` for an empty rectangle, or when a table is not
    /// of the grid's size.
    fn under(under: &UnderCells<'_>, rect: CellRect) -> Option<Self> {
        if rect.i0 >= rect.i1 || rect.j0 >= rect.j1 {
            return None;
        }
        let (width, rows) = ((rect.i1 - rect.i0) as usize, (rect.j1 - rect.j0) as usize);
        let cells = width * rows;
        let mut patch = Self {
            width,
            rows,
            heights: Vec::with_capacity(cells * 4),
            owners: Vec::with_capacity(cells * 2),
            classes: Vec::with_capacity(cells),
            gradients: Vec::with_capacity(cells * 8),
        };
        let stride = under.cells[0] as usize;
        for j in rect.j0 as usize..rect.j1 as usize {
            let row = j * stride + rect.i0 as usize..j * stride + rect.i1 as usize;
            for z_mm in under.z_mm.get(row.clone()).unwrap_or(&[]) {
                // The renderer's edge: a height is narrowed here.
                #[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
                patch
                    .heights
                    .extend_from_slice(&(*z_mm as f32).to_ne_bytes());
            }
            for owner in under.owners.get(row.clone()).unwrap_or(&[]) {
                // No run stays no run; a run is its place in the whole
                // plan, held under the mark for none.
                let run = if *owner == u16::MAX {
                    u16::MAX
                } else {
                    owner.saturating_add(under.first_run).min(u16::MAX - 1)
                };
                patch.owners.extend_from_slice(&run.to_ne_bytes());
            }
            let class = under.shading.classes.get(row.clone()).unwrap_or(&[]);
            let flag = under.flags.and_then(|f| f.get(row.clone()));
            for (k, class) in class.iter().enumerate() {
                let flag = flag.and_then(|f| f.get(k)).copied().unwrap_or(0);
                let uncut = if flag & UNCUT_FLAG != 0 { UNCUT_BIT } else { 0 };
                let gouge = if flag & GOUGE_FLAG != 0 { GOUGE_BIT } else { 0 };
                patch.classes.push(class | uncut | gouge);
            }
            for [dx, dy] in under.shading.gradients.get(row).unwrap_or(&[]) {
                patch.gradients.extend_from_slice(&dx.to_ne_bytes());
                patch.gradients.extend_from_slice(&dy.to_ne_bytes());
            }
        }
        let whole = patch.heights.len() == cells * 4
            && patch.owners.len() == cells * 2
            && patch.classes.len() == cells
            && patch.gradients.len() == cells * 8;
        whole.then_some(patch)
    }
}

/// The four textures of one face of a grid.
struct FaceTextures {
    heights: wgpu::Texture,
    owners: wgpu::Texture,
    classes: wgpu::Texture,
    gradients: wgpu::Texture,
}

/// The textures of one grid and the bind group that reads them.
struct GpuGrid {
    nx: u32,
    ny: u32,
    heights: wgpu::Texture,
    owners: wgpu::Texture,
    classes: wgpu::Texture,
    gradients: wgpu::Texture,
    /// The underside's, for a stock cut from both faces.
    under: Option<FaceTextures>,
    bind_group: wgpu::BindGroup,
    /// The run colour table the bind group was made with.
    run_capacity: usize,
}

/// The off-screen target.
struct Target {
    size_px: [u32; 2],
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::TextureView,
    /// The resolved picture's texture, which [`StockRenderer::picture`]
    /// reads back.
    picture: wgpu::Texture,
}

/// The renderer: its pipelines, the grid on the GPU, and the target.
pub struct StockRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    bed: wgpu::RenderPipeline,
    /// The stock solid, as at 100 %.
    solid: StockPipelines,
    /// The veil's depth pass.
    depth: StockPipelines,
    /// The veil's colour pass.
    veil: StockPipelines,
    globals: wgpu::Buffer,
    run_colours: wgpu::Buffer,
    run_capacity: usize,
    ramp: wgpu::Texture,
    max_side: u32,
    grid: Option<GpuGrid>,
    target: Option<Target>,
    texture: Option<egui::TextureId>,
    /// What the target shows, so the same picture is not drawn twice.
    drawn: Option<(Shot, Look, Extent)>,
    /// Whether a texture was written since the target was drawn.
    stale: bool,
    tool_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    overlay: wgpu::Buffer,
    overlay_bind: wgpu::BindGroup,
    /// The tool's mesh on the GPU, with what it was made of and its
    /// count of corners.
    tool: Option<(u64, wgpu::Buffer, u32)>,
    /// The lines on the GPU, likewise.
    lines: Option<(u64, wgpu::Buffer, u32)>,
    model_pipeline: wgpu::RenderPipeline,
    /// The device's largest buffer, bytes.
    max_buffer: u64,
    /// Each model's triangles on the GPU, by the key they were sent
    /// under, with their count of corners.
    meshes: HashMap<u64, (wgpu::Buffer, u32)>,
    /// Where the instances put them: what it was made of, the buffer,
    /// and each instance's triangles in the buffer's order.
    models: Option<(u64, wgpu::Buffer, Vec<u64>)>,
}

impl std::fmt::Debug for StockRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StockRenderer")
            .field("grid", &self.grid.as_ref().map(|g| (g.nx, g.ny)))
            .field("target", &self.target.as_ref().map(|t| t.size_px))
            .finish_non_exhaustive()
    }
}

/// A `usize` count as the `u32` wgpu asks for; counts here are cells of
/// a grid, far under 2³².
fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// `colour` as the shader takes it: sRGB-encoded, alpha one.
fn encoded(colour: Color32) -> [f32; 4] {
    let [r, g, b, _] = colour.to_normalized_gamma_f32();
    [r, g, b, 1.0]
}

/// A tint as the shader mixes it: its own colour, not multiplied by its
/// alpha, and the alpha as the share of it in the mix.
fn tint(colour: Color32) -> [f32; 4] {
    let [r, g, b, a] = colour.to_srgba_unmultiplied();
    [r, g, b, a].map(|channel| f32::from(channel) / 255.0)
}

impl StockRenderer {
    /// The pipelines, on the window's own device; no grid and no target
    /// yet.
    #[must_use]
    pub fn new(state: &egui_wgpu::RenderState) -> Self {
        let device = state.device.clone();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sim.stock"),
            source: wgpu::ShaderSource::Wgsl(include_str!("stock.wgsl").into()),
        });
        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: both,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: both,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let unfiltered = wgpu::TextureSampleType::Float { filterable: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sim.stock"),
            entries: &[
                buffer(0, wgpu::BufferBindingType::Uniform),
                texture(1, unfiltered),
                texture(2, wgpu::TextureSampleType::Uint),
                texture(3, wgpu::TextureSampleType::Uint),
                texture(4, unfiltered),
                buffer(5, wgpu::BufferBindingType::Storage { read_only: true }),
                texture(6, unfiltered),
                // The underside's four, read only for a stock cut from
                // both faces.
                texture(7, unfiltered),
                texture(8, wgpu::TextureSampleType::Uint),
                texture(9, wgpu::TextureSampleType::Uint),
                texture(10, unfiltered),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sim.stock"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let veil_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sim.stock.veil"),
            source: wgpu::ShaderSource::Wgsl(veil_source().into()),
        });
        let pipeline = |label, vertex, fragment, pass: StockPass| {
            let shader = match pass {
                StockPass::Opaque => &shader,
                StockPass::Depth | StockPass::Veil => &veil_shader,
            };
            let (blend, write_mask, depth_write, depth_compare) = match pass {
                StockPass::Opaque => (
                    None,
                    wgpu::ColorWrites::ALL,
                    true,
                    wgpu::CompareFunction::Less,
                ),
                StockPass::Depth => (
                    None,
                    wgpu::ColorWrites::empty(),
                    true,
                    wgpu::CompareFunction::Less,
                ),
                StockPass::Veil => (
                    Some(VEIL_BLEND),
                    wgpu::ColorWrites::ALL,
                    false,
                    wgpu::CompareFunction::Equal,
                ),
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some(vertex),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: TARGET_FORMAT,
                        blend,
                        write_mask,
                    })],
                }),
                // A wall is seen from either side: nothing is culled.
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(depth_write),
                    depth_compare: Some(depth_compare),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: SAMPLES,
                    ..wgpu::MultisampleState::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sim.globals"),
            size: GLOBALS_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ramp = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sim.ramp"),
            size: wgpu::Extent3d {
                width: count(DEPTH_STEPS),
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let (tool_pipeline, line_pipeline, model_pipeline, overlay, overlay_bind) =
            Self::overlays(&device);
        Self {
            tool_pipeline,
            line_pipeline,
            model_pipeline,
            max_buffer: device.limits().max_buffer_size,
            meshes: HashMap::new(),
            models: None,
            overlay,
            overlay_bind,
            tool: None,
            lines: None,
            bed: pipeline("sim.bed", "vs_bed", "fs_bed", StockPass::Opaque),
            solid: StockPipelines {
                tops: pipeline("sim.tops", "vs_top", "fs_stock", StockPass::Opaque),
                walls_x: pipeline("sim.walls.x", "vs_wall_x", "fs_stock", StockPass::Opaque),
                walls_y: pipeline("sim.walls.y", "vs_wall_y", "fs_stock", StockPass::Opaque),
                bottom: pipeline("sim.bottom", "vs_bottom", "fs_bottom", StockPass::Opaque),
                under_walls_x: pipeline(
                    "sim.under.x",
                    "vs_under_wall_x",
                    "fs_under",
                    StockPass::Opaque,
                ),
                under_walls_y: pipeline(
                    "sim.under.y",
                    "vs_under_wall_y",
                    "fs_under",
                    StockPass::Opaque,
                ),
            },
            depth: StockPipelines {
                tops: pipeline("sim.tops.depth", "vs_top", "fs_stock", StockPass::Depth),
                walls_x: pipeline(
                    "sim.walls.x.depth",
                    "vs_wall_x",
                    "fs_stock",
                    StockPass::Depth,
                ),
                walls_y: pipeline(
                    "sim.walls.y.depth",
                    "vs_wall_y",
                    "fs_stock",
                    StockPass::Depth,
                ),
                bottom: pipeline(
                    "sim.bottom.depth",
                    "vs_bottom",
                    "fs_bottom",
                    StockPass::Depth,
                ),
                under_walls_x: pipeline(
                    "sim.under.x.depth",
                    "vs_under_wall_x",
                    "fs_under",
                    StockPass::Depth,
                ),
                under_walls_y: pipeline(
                    "sim.under.y.depth",
                    "vs_under_wall_y",
                    "fs_under",
                    StockPass::Depth,
                ),
            },
            veil: StockPipelines {
                tops: pipeline("sim.tops.veil", "vs_top", "fs_stock", StockPass::Veil),
                walls_x: pipeline("sim.walls.x.veil", "vs_wall_x", "fs_stock", StockPass::Veil),
                walls_y: pipeline("sim.walls.y.veil", "vs_wall_y", "fs_stock", StockPass::Veil),
                bottom: pipeline("sim.bottom.veil", "vs_bottom", "fs_bottom", StockPass::Veil),
                under_walls_x: pipeline(
                    "sim.under.x.veil",
                    "vs_under_wall_x",
                    "fs_under",
                    StockPass::Veil,
                ),
                under_walls_y: pipeline(
                    "sim.under.y.veil",
                    "vs_under_wall_y",
                    "fs_under",
                    StockPass::Veil,
                ),
            },
            run_colours: Self::run_buffer(&device, MIN_RUN_COLOURS),
            run_capacity: MIN_RUN_COLOURS,
            max_side: device.limits().max_texture_dimension_2d,
            queue: state.queue.clone(),
            device,
            layout,
            globals,
            ramp,
            grid: None,
            target: None,
            texture: None,
            drawn: None,
            stale: true,
        }
    }

    /// The pipelines of `overlay.wgsl`, the tool's, the lines' and the
    /// models', with the uniform they share.
    fn overlays(
        device: &wgpu::Device,
    ) -> (
        wgpu::RenderPipeline,
        wgpu::RenderPipeline,
        wgpu::RenderPipeline,
        wgpu::Buffer,
        wgpu::BindGroup,
    ) {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sim.overlay"),
            source: wgpu::ShaderSource::Wgsl(include_str!("overlay.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sim.overlay"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sim.overlay"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline =
            |label, vertex, fragment, buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vertex),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        buffers,
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: TARGET_FORMAT,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::Less),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: SAMPLES,
                        ..wgpu::MultisampleState::default()
                    },
                    multiview_mask: None,
                    cache: None,
                })
            };
        let tool = pipeline(
            "sim.tool",
            "vs_tool",
            "fs_tool",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: TOOL_VERTEX_BYTES as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32],
            })],
        );
        let line = pipeline(
            "sim.lines",
            "vs_line",
            "fs_line",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: LINE_BYTES as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4],
            })],
        );
        // A model: its corners, and an instance where one puts them.
        // Nothing is culled (the pipeline's default), so a face is drawn
        // from either side.
        let model = pipeline(
            "sim.model",
            "vs_model",
            "fs_model",
            &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: MODEL_VERTEX_BYTES as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: PLACED_BYTES as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4,
                        6 => Float32x3, 7 => Float32x3, 8 => Float32x3
                    ],
                }),
            ],
        );
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sim.overlay"),
            size: OVERLAY_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sim.overlay"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        (tool, line, model, uniform, bind)
    }

    /// A vertex buffer holding `bytes`.
    fn vertex_buffer(&self, label: &str, bytes: &[u8]) -> wgpu::Buffer {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len().max(4) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, bytes);
        buffer
    }

    /// The tool to draw: the mesh `mesh` gives, made and sent only when
    /// `key` is not the one on the GPU. The next [`Self::draw`] draws
    /// anew.
    pub fn set_tool(&mut self, key: u64, mesh: impl FnOnce() -> ToolMesh) {
        if self.tool.as_ref().is_some_and(|(have, _, _)| *have == key) {
            return;
        }
        let mesh = mesh();
        let mut bytes = Vec::with_capacity(mesh.vertices.len() * TOOL_VERTEX_BYTES);
        for vertex in &mesh.vertices {
            let (p, n) = (vertex.position, vertex.normal);
            let part = match vertex.part {
                ToolPart::Cutter => 0.0_f32,
                ToolPart::Shank => 1.0,
            };
            // The renderer's edge: the mesh is narrowed here.
            #[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
            let corner = [
                p.x as f32, p.y as f32, p.z as f32, n.x as f32, n.y as f32, n.z as f32, part,
            ];
            for v in corner {
                bytes.extend_from_slice(&v.to_ne_bytes());
            }
        }
        let buffer = self.vertex_buffer("sim.tool", &bytes);
        self.tool = Some((key, buffer, count(mesh.vertices.len())));
        self.stale = true;
    }

    /// The lines to draw, made and sent only when `key` is not the one
    /// on the GPU.
    pub fn set_lines(&mut self, key: u64, lines: impl FnOnce() -> Vec<Line>) {
        if self.lines.as_ref().is_some_and(|(have, _, _)| *have == key) {
            return;
        }
        let lines = lines();
        let mut bytes = Vec::with_capacity(lines.len() * LINE_BYTES);
        for line in &lines {
            let [r, g, b, _] = line.colour.to_normalized_gamma_f32();
            // The shader reads the alpha as solid or dashed.
            let solid = if line.dashed { 0.0 } else { 1.0 };
            for v in line.a.into_iter().chain(line.b).chain([r, g, b, solid]) {
                bytes.extend_from_slice(&v.to_ne_bytes());
            }
        }
        let buffer = self.vertex_buffer("sim.lines", &bytes);
        self.lines = Some((key, buffer, count(lines.len())));
        self.stale = true;
    }

    /// Whether the triangles sent as `key` are on the GPU.
    #[must_use]
    pub fn has_mesh(&self, key: u64) -> bool {
        self.meshes.contains_key(&key)
    }

    /// Forgets every model's triangles but those sent as one of `keys`.
    pub fn keep_meshes(&mut self, keys: &[u64]) {
        self.meshes.retain(|key, _| keys.contains(key));
    }

    /// Sends `mesh`'s triangles to the GPU as `key`, in the model's own
    /// space: [`Self::set_models`] says where they are drawn.
    ///
    /// # Errors
    ///
    /// [`RenderError::ModelTooLarge`] for more triangles than the device
    /// has a buffer for, or than may be kept with those already there;
    /// nothing is sent.
    pub fn set_mesh(&mut self, key: u64, mesh: &TriMesh) -> Result<(), RenderError> {
        self.room_for(mesh.triangles().len())?;
        self.set_mesh_vertices(key, &MeshVertices::of(mesh))
    }

    /// [`Self::set_mesh`] with the vertices made already, on whatever
    /// thread made them.
    ///
    /// # Errors
    ///
    /// As [`Self::set_mesh`].
    pub fn set_mesh_vertices(
        &mut self,
        key: u64,
        vertices: &MeshVertices,
    ) -> Result<(), RenderError> {
        self.room_for(vertices.triangles)?;
        let corners = count(vertices.bytes.len() / MODEL_VERTEX_BYTES);
        let buffer = self.vertex_buffer("sim.model", &vertices.bytes);
        self.meshes.insert(key, (buffer, corners));
        self.stale = true;
        Ok(())
    }

    /// Whether `triangles` more may be kept on the GPU.
    fn room_for(&self, triangles: usize) -> Result<(), RenderError> {
        let held: u64 = self.meshes.values().map(|(buffer, _)| buffer.size()).sum();
        let most = triangles_that_fit(self.max_buffer, held);
        if triangles > most {
            return Err(RenderError::ModelTooLarge { triangles, most });
        }
        Ok(())
    }

    /// Where the models are drawn, made and sent only when `key` is not
    /// the one on the GPU. One whose triangles were not sent is not
    /// drawn.
    pub fn set_models(&mut self, key: u64, models: impl FnOnce() -> Vec<Placed>) {
        if self
            .models
            .as_ref()
            .is_some_and(|(have, _, _)| *have == key)
        {
            return;
        }
        let models = models();
        let mut bytes = Vec::with_capacity(models.len() * PLACED_BYTES);
        for placed in &models {
            placed.bytes(&mut bytes);
        }
        let buffer = self.vertex_buffer("sim.models", &bytes);
        let meshes = models.iter().map(|placed| placed.mesh).collect();
        self.models = Some((key, buffer, meshes));
        self.stale = true;
    }

    /// The overlay's uniform for `shot` and `look` over a stock of
    /// `extent`.
    fn overlay_bytes(shot: &Shot, look: &Look, extent: Extent) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(OVERLAY_BYTES);
        for v in shot.view_projection.iter().flatten() {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        let [x, y, z] = shot.tool_tip.unwrap_or([0.0; 3]);
        // A card is a few thousand pixels at most: exact in an `f32`.
        #[expect(clippy::cast_precision_loss, reason = "a card's size in pixels")]
        let (width, height) = (shot.size_px[0] as f32, shot.size_px[1] as f32);
        let scale = shot.pixels_per_point;
        // Beside the stock a model is drawn a little toward the eye
        // (`MODEL_PROUD_CELLS`); alone it is drawn where it is.
        let proud_mm = if look.stock_drawn {
            MODEL_PROUD_CELLS * extent.cell_mm
        } else {
            0.0
        };
        let [eye_x, eye_y, eye_z] = shot.eye;
        let from_below = if shot.tool_from_below { 1.0 } else { 0.0 };
        for v in [
            [x, y, z, from_below],
            encoded(look.tool.0),
            encoded(look.tool.1),
            [width, height, 1.5 * scale, 0.0],
            [DASH_PT.0 * scale, DASH_PT.1 * scale, 0.0, 0.0],
            encoded(look.model.unwrap_or(look.stock)),
            [eye_x, eye_y, eye_z, proud_mm],
        ]
        .iter()
        .flatten()
        {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        bytes
    }

    /// A run colour table of `capacity` colours.
    fn run_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sim.runs"),
            size: (capacity * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// A texture of the grid's size.
    fn cells_texture(
        &self,
        label: &str,
        nx: u32,
        ny: u32,
        format: wgpu::TextureFormat,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: nx,
                height: ny,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    /// The bind group reading `textures` and the run colour table.
    /// `under` is the underside's four; a stock cut from one face has
    /// none, and its own textures stand in their places, unread.
    fn bind(
        &self,
        heights: &wgpu::Texture,
        owners: &wgpu::Texture,
        classes: &wgpu::Texture,
        gradients: &wgpu::Texture,
        under: Option<&FaceTextures>,
    ) -> wgpu::BindGroup {
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (under_heights, under_owners, under_classes, under_gradients) = match under {
            Some(under) => (
                view(&under.heights),
                view(&under.owners),
                view(&under.classes),
                view(&under.gradients),
            ),
            None => (view(heights), view(owners), view(classes), view(gradients)),
        };
        let (heights, owners, classes, gradients, ramp) = (
            view(heights),
            view(owners),
            view(classes),
            view(gradients),
            view(&self.ramp),
        );
        let texture = |binding, view| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        };
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sim.stock"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.globals.as_entire_binding(),
                },
                texture(1, &heights),
                texture(2, &owners),
                texture(3, &classes),
                texture(4, &gradients),
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: self.run_colours.as_entire_binding(),
                },
                texture(6, &ramp),
                texture(7, &under_heights),
                texture(8, &under_owners),
                texture(9, &under_classes),
                texture(10, &under_gradients),
            ],
        })
    }

    /// Sends the cells of `changed` to the GPU: `field`'s heights and
    /// owners, `shading`'s classes and gradients, and `flags`, the
    /// check's, where there are any. `None` sends every cell, which a
    /// grid of another size does whatever is asked. The next
    /// [`Self::draw`] draws anew.
    ///
    /// # Errors
    ///
    /// [`RenderError::GridTooLarge`] for a grid the device has no
    /// texture for; nothing is sent.
    pub fn upload(
        &mut self,
        field: &Heightfield,
        shading: &Shading,
        flags: Option<&[u8]>,
        changed: Option<CellRect>,
    ) -> Result<(), RenderError> {
        let grid = field.grid();
        let (nx, ny) = (grid.nx(), grid.ny());
        if nx.max(ny) > self.max_side {
            return Err(RenderError::GridTooLarge {
                cells: nx.max(ny),
                most: self.max_side,
            });
        }
        let whole = CellRect {
            i0: 0,
            i1: nx,
            j0: 0,
            j1: ny,
        };
        let fits = self.grid.as_ref().is_some_and(|g| (g.nx, g.ny) == (nx, ny));
        let rect = if fits {
            changed.map_or(whole, |c| CellRect {
                i0: c.i0.min(nx),
                i1: c.i1.min(nx),
                j0: c.j0.min(ny),
                j1: c.j1.min(ny),
            })
        } else {
            let heights = self.cells_texture("sim.heights", nx, ny, wgpu::TextureFormat::R32Float);
            let owners = self.cells_texture("sim.owners", nx, ny, wgpu::TextureFormat::R16Uint);
            let classes = self.cells_texture("sim.classes", nx, ny, wgpu::TextureFormat::R8Uint);
            let gradients =
                self.cells_texture("sim.gradients", nx, ny, wgpu::TextureFormat::Rg32Float);
            let bind_group = self.bind(&heights, &owners, &classes, &gradients, None);
            self.grid = Some(GpuGrid {
                nx,
                ny,
                heights,
                owners,
                classes,
                gradients,
                under: None,
                bind_group,
                run_capacity: self.run_capacity,
            });
            whole
        };
        let Some(gpu) = self.grid.as_ref() else {
            return Ok(());
        };
        // Nothing to send, or a field and a shading of different grids:
        // nothing is sent rather than a torn picture.
        let Some(patch) = Patch::of(field, shading, flags, rect) else {
            return Ok(());
        };
        let (width, rows) = (patch.width, patch.rows);
        let Patch {
            heights,
            owners,
            classes,
            gradients,
            ..
        } = &patch;
        let write = |texture: &wgpu::Texture, bytes: &[u8], texel: usize| {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: rect.i0,
                        y: rect.j0,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(count(width * texel)),
                    rows_per_image: Some(count(rows)),
                },
                wgpu::Extent3d {
                    width: count(width),
                    height: count(rows),
                    depth_or_array_layers: 1,
                },
            );
        };
        write(&gpu.heights, heights, 4);
        write(&gpu.owners, owners, 2);
        write(&gpu.classes, classes, 1);
        write(&gpu.gradients, gradients, 8);
        self.stale = true;
        Ok(())
    }

    /// Whether an underside is on the GPU for the grid that is: a grid
    /// of another size, sent by [`Self::upload`], has none until
    /// [`Self::upload_under`] sends it whole.
    #[must_use]
    pub fn has_under(&self) -> bool {
        self.grid.as_ref().is_some_and(|gpu| gpu.under.is_some())
    }

    /// Sends the cells of `changed` of a stock's underside to the GPU;
    /// `None`, and a grid with no underside yet, sends every cell. The
    /// top face of the same grid is sent first ([`Self::upload`]): for
    /// another grid's cells nothing is sent. The underside is drawn when
    /// [`Extent::open_mm`] says the stock has two faces.
    pub fn upload_under(&mut self, under: &UnderCells<'_>, changed: Option<CellRect>) {
        let [nx, ny] = under.cells;
        let Some((had, same)) = self
            .grid
            .as_ref()
            .map(|gpu| (gpu.under.is_some(), (gpu.nx, gpu.ny) == (nx, ny)))
        else {
            return;
        };
        if !same {
            return;
        }
        let whole = CellRect {
            i0: 0,
            i1: nx,
            j0: 0,
            j1: ny,
        };
        if !had {
            let textures = FaceTextures {
                heights: self.cells_texture(
                    "sim.under.heights",
                    nx,
                    ny,
                    wgpu::TextureFormat::R32Float,
                ),
                owners: self.cells_texture(
                    "sim.under.owners",
                    nx,
                    ny,
                    wgpu::TextureFormat::R16Uint,
                ),
                classes: self.cells_texture(
                    "sim.under.classes",
                    nx,
                    ny,
                    wgpu::TextureFormat::R8Uint,
                ),
                gradients: self.cells_texture(
                    "sim.under.gradients",
                    nx,
                    ny,
                    wgpu::TextureFormat::Rg32Float,
                ),
            };
            let bind_group = self.grid.as_ref().map(|gpu| {
                self.bind(
                    &gpu.heights,
                    &gpu.owners,
                    &gpu.classes,
                    &gpu.gradients,
                    Some(&textures),
                )
            });
            if let (Some(gpu), Some(bind_group)) = (self.grid.as_mut(), bind_group) {
                gpu.under = Some(textures);
                gpu.bind_group = bind_group;
            }
        }
        let rect = match changed.filter(|_| had) {
            Some(c) => CellRect {
                i0: c.i0.min(nx),
                i1: c.i1.min(nx),
                j0: c.j0.min(ny),
                j1: c.j1.min(ny),
            },
            None => whole,
        };
        let Some(textures) = self.grid.as_ref().and_then(|gpu| gpu.under.as_ref()) else {
            return;
        };
        let Some(patch) = Patch::under(under, rect) else {
            return;
        };
        let write = |texture: &wgpu::Texture, bytes: &[u8], texel: usize| {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: rect.i0,
                        y: rect.j0,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(count(patch.width * texel)),
                    rows_per_image: Some(count(patch.rows)),
                },
                wgpu::Extent3d {
                    width: count(patch.width),
                    height: count(patch.rows),
                    depth_or_array_layers: 1,
                },
            );
        };
        write(&textures.heights, &patch.heights, 4);
        write(&textures.owners, &patch.owners, 2);
        write(&textures.classes, &patch.classes, 1);
        write(&textures.gradients, &patch.gradients, 8);
        self.stale = true;
    }

    /// The target of `size_px`, made anew when the card's size changed,
    /// and egui's handle to it.
    fn target(&mut self, state: &egui_wgpu::RenderState, size_px: [u32; 2]) -> egui::TextureId {
        if let (Some(target), Some(id)) = (&self.target, self.texture)
            && target.size_px == size_px
        {
            return id;
        }
        let texture = |label, format, sample_count, usage| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size_px[0],
                    height: size_px[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let picture = texture(
            "sim.target.picture",
            TARGET_FORMAT,
            1,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        let target = Target {
            size_px,
            colour: view(&texture(
                "sim.target.colour",
                TARGET_FORMAT,
                SAMPLES,
                attachment,
            )),
            depth: view(&texture(
                "sim.target.depth",
                DEPTH_FORMAT,
                SAMPLES,
                attachment,
            )),
            resolved: view(&picture),
            picture,
        };
        let mut egui_renderer = state.renderer.write();
        let id = if let Some(id) = self.texture {
            egui_renderer.update_egui_texture_from_wgpu_texture(
                &self.device,
                &target.resolved,
                wgpu::FilterMode::Linear,
                id,
            );
            id
        } else {
            egui_renderer.register_native_texture(
                &self.device,
                &target.resolved,
                wgpu::FilterMode::Linear,
            )
        };
        drop(egui_renderer);
        self.target = Some(target);
        self.texture = Some(id);
        self.drawn = None;
        id
    }

    /// The globals' bytes for a grid of `cells` on the board `extent`.
    fn globals_bytes(shot: &Shot, look: &Look, cells: [u32; 2], extent: Extent) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(GLOBALS_BYTES);
        for v in shot.view_projection.iter().flatten() {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        for v in [cells[0], cells[1], 0, 0] {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        let uncut = look.uncut.unwrap_or(crate::theme::NONE);
        let gouge = look.gouge.map_or([0.0; 4], tint);
        let bed = look.bed.unwrap_or(look.background);
        let size = [
            extent.cell_mm,
            extent.top_mm,
            extent.width_mm,
            extent.height_mm,
        ];
        let depth = [extent.deepest_mm, extent.open_mm.unwrap_or(0.0), 0.0, 0.0];
        for v in [
            size,
            depth,
            encoded(look.stock),
            encoded(bed),
            encoded(uncut),
            gouge,
        ]
        .iter()
        .flatten()
        {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        let colouring = match look.colouring {
            Colouring::Material => 0u32,
            Colouring::Operation => 1,
            Colouring::Depth => 2,
        };
        for v in [
            colouring,
            u32::from(look.uncut.is_some()),
            u32::from(look.gouge.is_some()),
            u32::from(extent.open_mm.is_some()),
        ] {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        bytes
    }

    /// Writes the run colours and the ramp of `look`, growing the run
    /// table when the plan has more runs than it holds.
    fn write_look(&mut self, look: &Look) {
        let wanted = look.runs.len().max(1);
        if wanted > self.run_capacity {
            self.run_capacity = wanted.next_power_of_two();
            self.run_colours = Self::run_buffer(&self.device, self.run_capacity);
        }
        if let Some(gpu) = &self.grid
            && gpu.run_capacity != self.run_capacity
        {
            let bind_group = self.bind(
                &gpu.heights,
                &gpu.owners,
                &gpu.classes,
                &gpu.gradients,
                gpu.under.as_ref(),
            );
            if let Some(gpu) = &mut self.grid {
                gpu.bind_group = bind_group;
                gpu.run_capacity = self.run_capacity;
            }
        }
        let mut runs = Vec::with_capacity(self.run_capacity * 16);
        for colour in &look.runs {
            for v in encoded(*colour) {
                runs.extend_from_slice(&v.to_ne_bytes());
            }
        }
        if !runs.is_empty() {
            self.queue.write_buffer(&self.run_colours, 0, &runs);
        }
        let mut ramp = Vec::with_capacity(DEPTH_STEPS * 16);
        for step in 0..DEPTH_STEPS {
            #[allow(clippy::cast_precision_loss, reason = "under 256 steps")]
            let t = step as f32 / (DEPTH_STEPS - 1) as f32;
            let [r, g, b] = ramp_linear(&look.ramp, t);
            for v in [gamma(r), gamma(g), gamma(b), 1.0] {
                ramp.extend_from_slice(&v.to_ne_bytes());
            }
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.ramp,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &ramp,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(count(DEPTH_STEPS * 16)),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: count(DEPTH_STEPS),
                height: 1,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Draws the stock and the models as `shot` sees them, unless the
    /// target already shows exactly that, and returns egui's handle to
    /// the picture. `None` when there is no room to draw, or `look` asks
    /// for a stock or a bed and none was sent.
    pub fn draw(
        &mut self,
        state: &egui_wgpu::RenderState,
        shot: Shot,
        look: &Look,
        extent: Extent,
    ) -> Option<egui::TextureId> {
        let size_px = [
            shot.size_px[0].min(self.max_side),
            shot.size_px[1].min(self.max_side),
        ];
        let needs_grid = look.stock_drawn || look.bed.is_some();
        if size_px[0] == 0 || size_px[1] == 0 || (needs_grid && self.grid.is_none()) {
            return None;
        }
        let id = self.target(state, size_px);
        let same = self
            .drawn
            .as_ref()
            .is_some_and(|(s, l, e)| *s == shot && l == look && *e == extent);
        if same && !self.stale {
            return Some(id);
        }
        if self.drawn.as_ref().is_none_or(|(_, l, _)| l != look) {
            self.write_look(look);
        }
        let (gpu, target) = (self.grid.as_ref(), self.target.as_ref()?);
        // Two faces are drawn only with an underside to read: until it
        // is sent the stock is drawn as cut from one.
        let two_faced = extent.open_mm.is_some() && gpu.is_some_and(|gpu| gpu.under.is_some());
        if let Some(gpu) = gpu {
            let told = Extent {
                open_mm: extent.open_mm.filter(|_| two_faced),
                ..extent
            };
            self.queue.write_buffer(
                &self.globals,
                0,
                &Self::globals_bytes(&shot, look, [gpu.nx, gpu.ny], told),
            );
        }
        self.queue
            .write_buffer(&self.overlay, 0, &Self::overlay_bytes(&shot, look, extent));
        let [r, g, b, _] = look.background.to_normalized_gamma_f32();
        // Encoded, as every colour in the target is.
        let clear = wgpu::Color {
            r: f64::from(r),
            g: f64::from(g),
            b: f64::from(b),
            a: 1.0,
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sim.stock"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sim.stock"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.colour,
                    depth_slice: None,
                    resolve_target: Some(&target.resolved),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        // Only the resolved picture is read.
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            // The eye under the bed sees the stock's underside.
            let below = shot.eye[2] < 0.0;
            // Against one depth buffer, in `plan`'s order: at 100 % the
            // lines and the tool over the stock; below it the stock last,
            // a veil over them.
            for draw in plan(look, below) {
                match draw {
                    Draw::Bed => {
                        let Some(gpu) = gpu else { continue };
                        pass.set_bind_group(0, &gpu.bind_group, &[]);
                        pass.set_pipeline(&self.bed);
                        pass.draw(0..6, 0..1);
                    }
                    Draw::Models => {
                        let Some((_, placed, meshes)) = &self.models else {
                            continue;
                        };
                        pass.set_bind_group(0, &self.overlay_bind, &[]);
                        pass.set_pipeline(&self.model_pipeline);
                        pass.set_vertex_buffer(1, placed.slice(..));
                        for (at, mesh) in meshes.iter().enumerate() {
                            let Some((buffer, corners)) = self.meshes.get(mesh) else {
                                continue;
                            };
                            if *corners == 0 {
                                continue;
                            }
                            let at = count(at);
                            pass.set_vertex_buffer(0, buffer.slice(..));
                            pass.draw(0..*corners, at..at + 1);
                        }
                    }
                    Draw::Stock(kind) => {
                        let Some(gpu) = gpu else { continue };
                        let draws = Draws::of(gpu.nx, gpu.ny);
                        let set = match kind {
                            StockPass::Opaque => &self.solid,
                            StockPass::Depth => &self.depth,
                            StockPass::Veil => {
                                pass.set_blend_constant(veil_constant(look));
                                &self.veil
                            }
                        };
                        pass.set_bind_group(0, &gpu.bind_group, &[]);
                        pass.set_pipeline(&set.tops);
                        pass.draw(0..draws.tops.0, 0..draws.tops.1);
                        pass.set_pipeline(&set.walls_x);
                        pass.draw(0..draws.walls_x.0, 0..draws.walls_x.1);
                        pass.set_pipeline(&set.walls_y);
                        pass.draw(0..draws.walls_y.0, 0..draws.walls_y.1);
                        if below || two_faced {
                            // A quad a cell, as the tops are.
                            pass.set_pipeline(&set.bottom);
                            pass.draw(0..draws.tops.0, 0..draws.tops.1);
                        }
                        if two_faced {
                            // The underside's own walls, an edge each
                            // as the top's are: seen from below, and
                            // from above through an opening.
                            pass.set_pipeline(&set.under_walls_x);
                            pass.draw(0..draws.walls_x.0, 0..draws.walls_x.1);
                            pass.set_pipeline(&set.under_walls_y);
                            pass.draw(0..draws.walls_y.0, 0..draws.walls_y.1);
                        }
                    }
                    Draw::Lines => {
                        if let Some((_, buffer, lines)) = &self.lines
                            && *lines > 0
                        {
                            pass.set_bind_group(0, &self.overlay_bind, &[]);
                            pass.set_pipeline(&self.line_pipeline);
                            pass.set_vertex_buffer(0, buffer.slice(..));
                            pass.draw(0..6, 0..*lines);
                        }
                    }
                    Draw::Tool => {
                        if let (Some((_, buffer, corners)), Some(_)) = (&self.tool, shot.tool_tip)
                            && *corners > 0
                        {
                            pass.set_bind_group(0, &self.overlay_bind, &[]);
                            pass.set_pipeline(&self.tool_pipeline);
                            pass.set_vertex_buffer(0, buffer.slice(..));
                            pass.draw(0..*corners, 0..1);
                        }
                    }
                }
            }
        }
        self.queue.submit([encoder.finish()]);
        self.drawn = Some((shot, look.clone(), extent));
        self.stale = false;
        Some(id)
    }

    /// The picture last drawn, read back from the GPU as its bytes are
    /// (sRGB-encoded, with their alpha), for tests of what is drawn.
    /// `None` before a picture is drawn, or when the read fails. It
    /// waits for the GPU.
    pub fn picture(&self) -> Option<egui::ColorImage> {
        self.drawn.as_ref()?;
        let target = self.target.as_ref()?;
        let [width, height] = target.size_px;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let row = (width * 4).div_ceil(align) * align;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sim.picture"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sim.picture"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target.picture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).ok()?;
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        {
            let mapped = buffer.slice(..).get_mapped_range().ok()?;
            for y in 0..height as usize {
                let at = y * row as usize;
                rgba.extend_from_slice(mapped.get(at..at + width as usize * 4)?);
            }
        }
        buffer.unmap();
        Some(egui::ColorImage::from_rgba_premultiplied(
            [width as usize, height as usize],
            &rgba,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> Look {
        let palette = &crate::theme::DARK;
        Look {
            background: palette.viewport_bg,
            stock: palette.sim_stock,
            bed: Some(palette.sim_bed),
            colouring: Colouring::Operation,
            runs: vec![palette.operation(0)],
            ramp: palette.depth_ramp,
            uncut: Some(palette.status_warning.stroke),
            gouge: Some(palette.status_gouge),
            tool: (palette.sim_tool, palette.sim_tool_shank),
            stock_opacity_percent: 100,
            model: None,
            stock_drawn: true,
        }
    }

    /// Capability 117a and `design.md`, "The renderer", Stock opacity: at
    /// 100 % the draws are the ones the stock always had, in their
    /// order (the bed, the stock solid, the lines, the tool), so the
    /// picture is the one it was; below it, the bed, the lines and the
    /// tool come first, opaque, and then the stock twice, its depth and
    /// then its nearest surface blended over them.
    #[test]
    fn an_opaque_stock_is_drawn_as_before_and_a_veil_last() {
        use Draw::{Bed, Lines, Stock, Tool};
        let mut look = look();
        assert_eq!(
            plan(&look, false),
            [Bed, Stock(StockPass::Opaque), Lines, Tool],
            "as before at 100 %"
        );
        look.bed = None;
        assert_eq!(plan(&look, false), [Stock(StockPass::Opaque), Lines, Tool]);
        look.bed = Some(crate::theme::DARK.sim_bed);
        for percent in [10, 40, 95, 99] {
            look.stock_opacity_percent = percent;
            assert_eq!(
                plan(&look, false),
                [
                    Bed,
                    Lines,
                    Tool,
                    Stock(StockPass::Depth),
                    Stock(StockPass::Veil)
                ],
                "at {percent} %"
            );
        }
    }

    /// `design.md`, "The renderer", Stock opacity: the veil's two passes
    /// share a module whose clip position is `@invariant`, so `Equal`
    /// finds the depth the first pass wrote, and it differs from
    /// `stock.wgsl`, which the solid stock keeps, by that word alone. The
    /// colour is blended by the opacity, `Constant` over
    /// `OneMinusConstant`, and the alpha keeps the target's 1, since egui
    /// would show the card through less.
    #[test]
    fn the_veil_has_an_invariant_position_and_keeps_alpha() {
        let stock = include_str!("stock.wgsl");
        let varyings = "@builtin(position) clip: vec4<f32>,";
        assert_eq!(stock.matches(varyings).count(), 1);
        assert_eq!(stock.find(CLIP), stock.find(varyings), "the stock's first");
        assert!(!stock.contains("@invariant"));
        let veil = veil_source();
        assert_eq!(veil.matches("@invariant").count(), 1, "{veil}");
        assert!(veil.contains(&format!("@invariant {varyings}")));
        assert_eq!(veil.replacen("@invariant ", "", 1), stock);

        assert_eq!(
            VEIL_BLEND.color,
            wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Constant,
                dst_factor: wgpu::BlendFactor::OneMinusConstant,
                operation: wgpu::BlendOperation::Add,
            }
        );
        assert_eq!(
            VEIL_BLEND.alpha,
            wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            }
        );
        let mut look = look();
        look.stock_opacity_percent = 40;
        let constant = veil_constant(&look);
        for channel in [constant.r, constant.g, constant.b, constant.a] {
            assert!((channel - 0.4).abs() < 1e-9, "{constant:?}");
        }
    }

    /// The globals are laid out as `stock.wgsl` declares them: a matrix,
    /// the counts, the sizes, three colours, the mode.
    #[test]
    fn the_globals_match_the_shader() {
        let shot = Shot {
            view_projection: [[1.0, 0.0, 0.0, 0.0]; 4],
            eye: [7.0, -8.0, 9.0],
            size_px: [640, 480],
            tool_tip: Some([10.0, 20.0, 3.0]),
            tool_from_below: false,
            pixels_per_point: 2.0,
        };
        // The overlay's uniform: the matrix, the tip, two colours, the
        // picture's size with the line's width, the dashes.
        let extent = Extent {
            cell_mm: 0.166,
            top_mm: 11.8,
            width_mm: 170.0,
            height_mm: 120.0,
            deepest_mm: 11.8,
            open_mm: None,
        };
        let overlay = StockRenderer::overlay_bytes(&shot, &look(), extent);
        assert_eq!(overlay.len(), OVERLAY_BYTES);
        let float = |at: usize| {
            let mut four = [0u8; 4];
            four.copy_from_slice(&overlay[at..at + 4]);
            f32::from_ne_bytes(four)
        };
        assert!((float(64) - 10.0).abs() < 1e-6 && (float(72) - 3.0).abs() < 1e-6);
        assert!((float(112) - 640.0).abs() < 1e-6 && (float(120) - 3.0).abs() < 1e-6);
        assert!((float(128) - 10.0).abs() < 1e-6 && (float(132) - 8.0).abs() < 1e-6);
        // The eye, and beside a stock how far toward it a model is
        // drawn: a cell and a half.
        assert!((float(160) - 7.0).abs() < 1e-6 && (float(168) - 9.0).abs() < 1e-6);
        assert!((float(172) - 1.5 * 0.166).abs() < 1e-6);
        // With no model shown the colour's row holds the stock's; with
        // one, the model's, and alone it is drawn where it is.
        let alone = Look {
            model: Some(crate::theme::DARK.sim_model),
            stock_drawn: false,
            ..look()
        };
        let overlay = StockRenderer::overlay_bytes(&shot, &alone, extent);
        let float = |at: usize| {
            let mut four = [0u8; 4];
            four.copy_from_slice(&overlay[at..at + 4]);
            f32::from_ne_bytes(four)
        };
        let model = crate::theme::DARK.sim_model.to_array();
        for (k, want) in model.iter().take(3).enumerate() {
            let got = float(144 + 4 * k);
            assert!((got - f32::from(*want) / 255.0).abs() < 0.01, "{k}: {got}");
        }
        assert!(float(172).abs() < 1e-9, "a model alone is not moved");
        let fields = |source: &str, name: &str| -> Vec<String> {
            source
                .split(&format!("struct {name} {{"))
                .nth(1)
                .and_then(|rest| rest.split('}').next())
                .map(|body| {
                    body.lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !l.starts_with("//"))
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(
            fields(include_str!("overlay.wgsl"), "Overlay"),
            [
                "view_proj: mat4x4<f32>,",
                "tip: vec4<f32>,",
                "cutter: vec4<f32>,",
                "shank: vec4<f32>,",
                "screen: vec4<f32>,",
                "gap: vec4<f32>,",
                "model: vec4<f32>,",
                "eye: vec4<f32>,",
            ]
        );
        let bytes = StockRenderer::globals_bytes(&shot, &look(), [1024, 723], extent);
        assert_eq!(bytes.len(), GLOBALS_BYTES);
        let word = |at: usize| {
            let mut four = [0u8; 4];
            four.copy_from_slice(&bytes[at..at + 4]);
            four
        };
        assert_eq!(u32::from_ne_bytes(word(64)), 1024);
        assert_eq!(u32::from_ne_bytes(word(68)), 723);
        assert!((f32::from_ne_bytes(word(84)) - 11.8).abs() < 1e-6);
        assert!((f32::from_ne_bytes(word(96)) - 11.8).abs() < 1e-6);
        // The gouge's tint: the error colour, 60 % of it mixed in.
        let error = crate::theme::DARK.status_error.stroke.to_array();
        for (k, want) in error.iter().take(3).enumerate() {
            let got = f32::from_ne_bytes(word(160 + 4 * k));
            assert!((got - f32::from(*want) / 255.0).abs() < 0.01, "{k}: {got}");
        }
        assert!((f32::from_ne_bytes(word(172)) - 0.6).abs() < 1e-3);
        // By operation, with uncut material and gouges shown.
        assert_eq!(u32::from_ne_bytes(word(176)), 1);
        assert_eq!(u32::from_ne_bytes(word(180)), 1);
        assert_eq!(u32::from_ne_bytes(word(184)), 1);
        // A stock cut from one face: no open threshold, and the mode
        // says there is no underside to read, so the shader works out
        // what it did before there were two; the tool stands tip down.
        assert_eq!(f32::from_ne_bytes(word(100)).to_bits(), 0.0_f32.to_bits());
        assert_eq!(u32::from_ne_bytes(word(188)), 0);
        assert_eq!(float(76).to_bits(), 0.0_f32.to_bits());
        // Cut from both: the threshold, the mode, and a bottom side's
        // tool from below.
        let both = Extent {
            open_mm: Some(0.01),
            ..extent
        };
        let two = StockRenderer::globals_bytes(&shot, &look(), [1024, 723], both);
        let at = |bytes: &[u8], at: usize| {
            let mut four = [0u8; 4];
            four.copy_from_slice(&bytes[at..at + 4]);
            four
        };
        assert!((f32::from_ne_bytes(at(&two, 100)) - 0.01).abs() < 1e-9);
        assert_eq!(u32::from_ne_bytes(at(&two, 188)), 1);
        assert_eq!(two[..100], bytes[..100], "nothing else differs");
        assert_eq!(two[104..188], bytes[104..188]);
        let from_below = Shot {
            tool_from_below: true,
            ..shot
        };
        let under = StockRenderer::overlay_bytes(&from_below, &look(), extent);
        assert!((f32::from_ne_bytes(at(&under, 76)) - 1.0).abs() < 1e-9);
        // Neither shown: no tint, and the mode says so.
        let plain = Look {
            uncut: None,
            gouge: None,
            ..look()
        };
        let bytes = StockRenderer::globals_bytes(&shot, &plain, [1024, 723], extent);
        let word = |at: usize| {
            let mut four = [0u8; 4];
            four.copy_from_slice(&bytes[at..at + 4]);
            u32::from_ne_bytes(four)
        };
        assert_eq!((word(180), word(184)), (0, 0));

        let source = include_str!("stock.wgsl");
        let fields: Vec<&str> = source
            .split("struct Globals {")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .map(|body| {
                body.lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with("//"))
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            fields,
            [
                "view_proj: mat4x4<f32>,",
                "cells: vec4<u32>,",
                "size: vec4<f32>,",
                "depth: vec4<f32>,",
                "stock: vec4<f32>,",
                "bed: vec4<f32>,",
                "uncut: vec4<f32>,",
                "gouge: vec4<f32>,",
                "mode: vec4<u32>,",
            ]
        );
    }

    /// Ported from upstream's `gpuMesh.test.ts` and
    /// `instancedBoundary.test.ts`, as the counts the draws ask for: a
    /// quad a cell, none shared; a wall on every edge of the grid, its
    /// outer edges among them.
    #[test]
    fn one_top_a_cell_and_a_wall_an_edge() {
        for (nx, ny) in [(1_u32, 1_u32), (3, 2), (1024, 723)] {
            let draws = Draws::of(nx, ny);
            let quads = |(vertices, instances): (u32, u32)| {
                assert_eq!(vertices % 6, 0);
                u64::from(vertices / 6) * u64::from(instances)
            };
            assert_eq!(quads(draws.tops), u64::from(nx) * u64::from(ny));
            // Between columns, and the two sides: nx + 1 a row.
            assert_eq!(quads(draws.walls_x), u64::from(nx + 1) * u64::from(ny));
            assert_eq!(quads(draws.walls_y), u64::from(nx) * u64::from(ny + 1));
        }
        // A 3 × 2 grid: 6 tops and its 17 edges.
        let draws = Draws::of(3, 2);
        assert_eq!(draws.tops, (18, 2));
        assert_eq!(draws.walls_x, (24, 2));
        assert_eq!(draws.walls_y, (18, 3));
    }

    /// A change sends its rectangle's cells and no others: each
    /// texture's bytes are that many texels, row by row from the
    /// rectangle's corner, the check's flag folded into the classes.
    #[test]
    fn only_the_changed_rectangle_is_sent() {
        use dc_geometry::Point3;
        use dc_job::sim::{CellSpec, Cutter, Grid, SimMove};

        let grid = Grid::of(8.0, 6.0, CellSpec::CellMm(1.0)).unwrap();
        let mut field = Heightfield::uncut(grid, 10.0).unwrap();
        // A slot along Y = 2.5 from X = 2.5 to 5.5, 3 mm deep: cells
        // (2..6, 2) at the least.
        field.cut(
            &SimMove::cut(Point3::new(2.5, 2.5, 7.0), Point3::new(5.5, 2.5, 7.0), 1.0),
            (0.0, 1.0),
            &Cutter::Flat { radius_mm: 0.4 },
            7,
        );
        let shading = Shading::of(&field);
        let mut flags = vec![0_u8; grid.len()];
        flags[2 * 8 + 3] = UNCUT_FLAG;
        // A gouge beside it, and a cell that is both.
        flags[2 * 8 + 4] = GOUGE_FLAG;
        flags[8 + 2] = UNCUT_FLAG | GOUGE_FLAG;
        let rect = CellRect {
            i0: 2,
            i1: 5,
            j0: 1,
            j1: 3,
        };
        let patch = Patch::of(&field, &shading, Some(&flags), rect).unwrap();
        assert_eq!((patch.width, patch.rows), (3, 2));
        assert_eq!(patch.heights.len(), 6 * 4);
        assert_eq!(patch.owners.len(), 6 * 2);
        assert_eq!(patch.classes.len(), 6);
        assert_eq!(patch.gradients.len(), 6 * 8);
        let height = |k: usize| {
            let mut four = [0u8; 4];
            four.copy_from_slice(&patch.heights[k * 4..k * 4 + 4]);
            f32::from_ne_bytes(four)
        };
        let owner = |k: usize| {
            let mut two = [0u8; 2];
            two.copy_from_slice(&patch.owners[k * 2..k * 2 + 2]);
            u16::from_ne_bytes(two)
        };
        // Row 1 is uncut; row 2 is the slot, cut by run 7.
        for k in 0..3 {
            assert!((height(k) - 10.0).abs() < 1e-6, "cell {k}");
            assert_eq!(owner(k), u16::MAX);
            assert!((height(3 + k) - 7.0).abs() < 1e-6, "cell {}", 3 + k);
            assert_eq!(owner(3 + k), 7);
        }
        // The flagged cell is (3, 2): the second of the patch's row 2.
        let flagged: Vec<bool> = patch.classes.iter().map(|c| c & UNCUT_BIT != 0).collect();
        assert_eq!(flagged, [true, false, false, false, true, false]);
        // The gouges are (4, 2), the patch's last cell, and (2, 1), its
        // first, which carries both bits for the shader to choose by.
        let gouged: Vec<bool> = patch.classes.iter().map(|c| c & GOUGE_BIT != 0).collect();
        assert_eq!(gouged, [true, false, false, false, false, true]);

        // Nothing for an empty rectangle, or a shading of another grid.
        let empty = CellRect {
            i0: 4,
            i1: 4,
            j0: 0,
            j1: 6,
        };
        assert_eq!(Patch::of(&field, &shading, None, empty), None);
        assert_eq!(Patch::of(&field, &Shading::default(), None, rect), None);
    }

    /// Phase 7, capability 133, and ADR-0003's amendment of 2026-12-06:
    /// the models are solid and drawn before the stock, so an opaque
    /// stock hides what it covers of them and a veil is laid over them;
    /// with nothing cut the stock is not drawn at all; and from under
    /// the bed the bed is not drawn, where it would hide everything.
    #[test]
    fn the_models_are_drawn_before_the_stock_and_no_bed_from_below() {
        use Draw::{Bed, Lines, Models, Stock, Tool};
        let mut look = Look {
            model: Some(crate::theme::DARK.sim_model),
            ..look()
        };
        assert_eq!(
            plan(&look, false),
            [Bed, Models, Stock(StockPass::Opaque), Lines, Tool]
        );
        assert_eq!(
            plan(&look, true),
            [Models, Stock(StockPass::Opaque), Lines, Tool]
        );
        look.stock_opacity_percent = 40;
        assert_eq!(
            plan(&look, false),
            [
                Bed,
                Models,
                Lines,
                Tool,
                Stock(StockPass::Depth),
                Stock(StockPass::Veil)
            ]
        );
        look.stock_drawn = false;
        assert_eq!(plan(&look, false), [Bed, Models, Lines, Tool]);
        look.bed = None;
        look.stock_opacity_percent = 100;
        assert_eq!(plan(&look, true), [Models, Lines, Tool], "a model alone");
    }

    /// The numbers of `bytes`, as the GPU reads them.
    fn floats(bytes: &[u8]) -> Vec<f32> {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|four| f32::from_ne_bytes(*four))
            .collect()
    }

    /// A model's triangles as they are sent: three corners a triangle,
    /// none shared, each with its face's direction, one long and
    /// outward; the corners span the mesh's own box. A mirrored mesh's
    /// faces still look outward (`TriMesh::map` reverses their winding),
    /// and a triangle of no area is left out.
    #[test]
    fn a_models_triangles_are_sent_with_their_faces_directions() {
        use dc_geometry::Point3;
        use dc_geometry::mesh::shapes;

        let ball = shapes::ball(10.0, 24, 12);
        let mirrored = ball
            .mesh()
            .map(&Affine3::scale(-1.0, 1.0, 1.0).then(Affine3::translate(3.0, 0.0, 0.0)))
            .unwrap();
        for (mesh, centre) in [
            (ball.mesh(), [0.0, 0.0, 10.0]),
            (&mirrored, [3.0, 0.0, 10.0]),
        ] {
            let bytes = mesh_bytes(mesh);
            let triangles = mesh.triangles().len();
            assert_eq!(bytes.len(), triangles * 3 * MODEL_VERTEX_BYTES);
            let numbers = floats(&bytes);
            let corners: Vec<[f32; 6]> = numbers.as_chunks::<6>().0.to_vec();
            assert_eq!(corners.len(), triangles * 3);
            let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
            for [x, y, z, nx, ny, nz] in &corners {
                let length = (nx * nx + ny * ny + nz * nz).sqrt();
                assert!((length - 1.0).abs() < 1e-5, "one long: {length}");
                let out = [x - centre[0], y - centre[1], z - centre[2]];
                let facing = out[0] * nx + out[1] * ny + out[2] * nz;
                assert!(facing > 0.0, "a face of a ball looks away from its centre");
                for (k, v) in [x, y, z].into_iter().enumerate() {
                    low[k] = low[k].min(*v);
                    high[k] = high[k].max(*v);
                }
            }
            for [a, b, c] in corners.as_chunks::<3>().0 {
                assert_eq!(a[3..], b[3..], "a face is flat");
                assert_eq!(a[3..], c[3..]);
            }
            let bounds = mesh.bounds();
            #[expect(clippy::cast_possible_truncation, reason = "as the renderer narrows")]
            let want = (
                [
                    bounds.min.x as f32,
                    bounds.min.y as f32,
                    bounds.min.z as f32,
                ],
                [
                    bounds.max.x as f32,
                    bounds.max.y as f32,
                    bounds.max.z as f32,
                ],
            );
            assert_eq!((low, high), want);
        }

        // One triangle with an area and one with none.
        let sliver = TriMesh::new(
            vec![
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(4.0, 0.0, 0.0),
                Point3::new(0.0, 4.0, 0.0),
                Point3::new(8.0, 0.0, 0.0),
            ],
            vec![[0, 1, 2], [0, 1, 3]],
        )
        .unwrap();
        let bytes = mesh_bytes(&sliver);
        assert_eq!(bytes.len(), 3 * MODEL_VERTEX_BYTES);
        assert_eq!(floats(&bytes)[3..6], [0.0, 0.0, 1.0], "wound from above");
    }

    /// The mesh pass under a mirror (two-sided design, "The renderer";
    /// slice 25 left it unchecked): a model placed by a matrix that
    /// mirrors it. Three placements of the committed two-sided
    /// project's model are sent as the pass sends them: the project's
    /// own; the same under an instance mirrored in plan (the Mirror
    /// command's, a determinant below 0); and the bottom side's view of
    /// it, the model seen from below under the turn's plan mirror, which
    /// together are the solid turned over. In each, every face's
    /// direction as the vertex shader maps it (`normal_map`) looks away
    /// from the solid's middle, so it is lit from outside. The winding
    /// as placed is reversed exactly where the placement mirrors, which
    /// is why the pass may cull nothing, and it culls nothing.
    #[test]
    fn a_mirrored_model_is_sent_with_its_faces_looking_outward() {
        use dc_app::sim::{model_place, model_surface};
        use dc_geometry::{Point3, Transform};
        use dc_project::Face;

        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../dc-project/tests/fixtures/dcv/v33/two-sided.dcv"
        );
        let project = dc_project::load(&std::fs::read(path).unwrap())
            .unwrap()
            .project;
        let thickness_mm = project.stock.thickness_mm.unwrap();
        let view = project.on_side(Face::Bottom).unwrap();
        let placed = |project: &dc_project::Project, mirror: Option<Transform>| {
            let model = project.models.first().expect("the fixture has a model");
            let instance = project
                .instances
                .iter()
                .find(|instance| {
                    project.definitions[&instance.definition].model.as_ref() == Some(&model.id)
                })
                .expect("an instance places it");
            let natural = dc_job::model::local_box(model).unwrap().natural_height_mm;
            let transform = mirror.map_or(instance.transform, |m| instance.transform.then(m));
            let place = model_place(
                transform,
                natural,
                instance.z_top_mm.unwrap(),
                instance.z_bottom_mm.unwrap(),
            );
            (model_surface(model).expect("a mesh"), place)
        };
        let cases = [
            ("as placed", placed(&project, None), false),
            (
                "mirrored in plan",
                placed(&project, Some(Transform::scale(-1.0, 1.0))),
                true,
            ),
            ("seen from below, turned over", placed(&view, None), true),
        ];
        let mut spans = Vec::new();
        for (what, (mesh, place), mirrors) in cases {
            assert_eq!(place.determinant() < 0.0, mirrors, "{what}");
            let bytes = mesh_bytes(&mesh);
            let numbers = floats(&bytes);
            let corners: Vec<[f32; 6]> = numbers.as_chunks::<6>().0.to_vec();
            assert_eq!(corners.len(), mesh.triangles().len() * 3, "{what}");
            let normals = normal_map(place);
            let at = |c: &[f32; 6]| {
                place.apply(Point3::new(
                    f64::from(c[0]),
                    f64::from(c[1]),
                    f64::from(c[2]),
                ))
            };
            let mapped = |c: &[f32; 6]| {
                let n = [f64::from(c[3]), f64::from(c[4]), f64::from(c[5])];
                // As `vs_model`: the map's rows as the matrix's columns.
                let [x, y, z] = normals;
                [
                    x[0] * n[0] + y[0] * n[1] + z[0] * n[2],
                    x[1] * n[0] + y[1] * n[1] + z[1] * n[2],
                    x[2] * n[0] + y[2] * n[1] + z[2] * n[2],
                ]
            };
            let points: Vec<Point3> = corners.iter().map(at).collect();
            #[allow(clippy::cast_precision_loss, reason = "a few corners")]
            let count = points.len() as f64;
            let middle = points.iter().fold([0.0; 3], |m, p| {
                [m[0] + p.x / count, m[1] + p.y / count, m[2] + p.z / count]
            });
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            for (three, placed) in corners
                .as_chunks::<3>()
                .0
                .iter()
                .zip(points.as_chunks::<3>().0)
            {
                let [a, b, c] = placed;
                let centre = [
                    (a.x + b.x + c.x) / 3.0 - middle[0],
                    (a.y + b.y + c.y) / 3.0 - middle[1],
                    (a.z + b.z + c.z) / 3.0 - middle[2],
                ];
                let sent = mapped(&three[0]);
                assert!(
                    dot(sent, centre) > 0.0,
                    "{what}: a face's direction looks into the solid"
                );
                // The winding as placed, against the direction sent.
                let (u, v) = (
                    [b.x - a.x, b.y - a.y, b.z - a.z],
                    [c.x - a.x, c.y - a.y, c.z - a.z],
                );
                let wound = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                assert_eq!(
                    dot(wound, sent) < 0.0,
                    mirrors,
                    "{what}: the winding is reversed where the placement mirrors"
                );
            }
            let (low, high) = points.iter().fold((f64::MAX, f64::MIN), |(low, high), p| {
                (low.min(p.z), high.max(p.z))
            });
            spans.push((low, high));
        }
        // The view's solid is the project's turned over: what was its
        // underside is its top, measured from the other face.
        let ((low, high), (turned_low, turned_high)) = (spans[0], spans[2]);
        assert!((turned_high - (thickness_mm - low)).abs() < 1e-6);
        assert!((turned_low - (thickness_mm - high)).abs() < 1e-6);
        // Nothing is culled: a face wound the other way is still drawn.
        let source = include_str!("renderer.rs");
        assert!(!source.contains(concat!("cull_mode: ", "Some(")));
    }

    /// The largest model a file may hold fits a buffer of wgpu's default
    /// limit, 256 MiB, with room to spare, and seven of them are kept at
    /// once; past either the model is refused, and the Simulate step
    /// says so in place of the picture (`sim.view.model_too_large`), as
    /// it does for a grid finer than the device's largest texture. A
    /// heightmap's drawn surface is far under both.
    #[test]
    fn the_largest_model_fits_a_default_device() {
        let triangle = (3 * MODEL_VERTEX_BYTES) as u64;
        assert_eq!(triangle, 72);
        let default_limit = wgpu::Limits::default().max_buffer_size;
        assert_eq!(default_limit, 256 << 20);
        let largest = dc_geometry::MAX_TRIANGLES;
        assert!(triangles_that_fit(default_limit, 0) >= largest);
        assert!(triangles_that_fit(default_limit, 6 * largest as u64 * triangle) >= largest);
        assert!(triangles_that_fit(default_limit, 7 * largest as u64 * triangle) < largest);
        assert_eq!(triangles_that_fit(default_limit, MODELS_BYTES_MOST), 0);
        // A device with a small buffer takes what the buffer holds.
        assert_eq!(triangles_that_fit(72_000, 0), 1000);
        let cells = dc_app::sim::HEIGHTMAP_MESH_CELLS as usize;
        assert!(2 * cells * cells + 12 * cells < largest);
    }

    /// An instance is sent as `overlay.wgsl`'s `ModelPlace` reads it:
    /// the map's columns, the move last with a 1, then the columns of
    /// the map of its faces' directions; and a corner as `ModelCorner`.
    #[test]
    fn an_instance_is_sent_as_the_shader_reads_it() {
        let place = Affine3::scale(2.0, 3.0, 4.0).then(Affine3::translate(5.0, 6.0, 7.0));
        let placed = Placed::of(9, place);
        assert_eq!(placed.mesh, 9);
        let mut bytes = Vec::new();
        placed.bytes(&mut bytes);
        assert_eq!(bytes.len(), PLACED_BYTES);
        let got = floats(&bytes);
        assert_eq!(got[0..4], [2.0, 0.0, 0.0, 0.0]);
        assert_eq!(got[4..8], [0.0, 3.0, 0.0, 0.0]);
        assert_eq!(got[8..12], [0.0, 0.0, 4.0, 0.0]);
        assert_eq!(got[12..16], [5.0, 6.0, 7.0, 1.0]);
        // A face that looks along X is squeezed least by the scales
        // along Y and Z: 3 × 4, and so on.
        assert_eq!(got[16..19], [12.0, 0.0, 0.0]);
        assert_eq!(got[19..22], [0.0, 8.0, 0.0]);
        assert_eq!(got[22..25], [0.0, 0.0, 6.0]);

        let source = include_str!("overlay.wgsl");
        for (name, wanted) in [
            (
                "ModelCorner",
                vec![
                    "@location(0) position: vec3<f32>,",
                    "@location(1) normal: vec3<f32>,",
                ],
            ),
            (
                "ModelPlace",
                vec![
                    "@location(2) x: vec4<f32>,",
                    "@location(3) y: vec4<f32>,",
                    "@location(4) z: vec4<f32>,",
                    "@location(5) w: vec4<f32>,",
                    "@location(6) nx: vec3<f32>,",
                    "@location(7) ny: vec3<f32>,",
                    "@location(8) nz: vec3<f32>,",
                ],
            ),
        ] {
            let body = source
                .split(&format!("struct {name} {{"))
                .nth(1)
                .and_then(|rest| rest.split('}').next())
                .unwrap_or_default();
            let fields: Vec<&str> = body
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with("//"))
                .collect();
            assert_eq!(fields, wanted, "{name}");
        }
        assert_eq!(MODEL_VERTEX_BYTES, 2 * 12);
        assert_eq!(PLACED_BYTES, 100);
    }

    /// The shader's bits are the app's.
    #[test]
    fn the_class_bits_match_the_shader() {
        let source = include_str!("stock.wgsl");
        for (name, bit) in [
            ("EAST_STEP", dc_app::sim::EAST_STEP),
            ("NORTH_STEP", dc_app::sim::NORTH_STEP),
            ("UNCUT", UNCUT_BIT),
            ("GOUGE", GOUGE_BIT),
        ] {
            assert!(
                source.contains(&format!("const {name}: u32 = {bit}u;")),
                "{name}"
            );
        }
        assert!(source.contains("const NO_OWNER: u32 = 65535u;"));
        // Where a cell is both, the gouge is what is drawn: its test
        // comes first, and uncut material's is its `else`.
        let gouge = source.find("(flagged & GOUGE) != 0u").expect("the gouge");
        let uncut = source
            .find("} else if globals.mode.y != 0u && (flagged & UNCUT) != 0u")
            .expect("uncut material, where there is no gouge");
        assert!(gouge < uncut);
    }

    /// The underside as it is sent (two-sided design, "The renderer"):
    /// for the cells of a rectangle, the heights as they are given, in
    /// project Z and on the top face's cells, narrowed and nothing
    /// else; a cut cell's run counted on from the top side's runs, an
    /// uncut cell's left as none; the step classes with the bottom
    /// face's flags. The shader reads them at the top's own cell: it
    /// has no mirror, and reads none of it for a stock of one face.
    #[test]
    fn the_underside_is_sent_on_the_top_faces_cells() {
        let z_mm = [0.0, 1.5, 2.25, 0.0, 6.0, 0.0];
        let owners = [u16::MAX, 0, 1, u16::MAX, 1, u16::MAX];
        let shading = Shading {
            classes: vec![0, dc_app::sim::EAST_STEP, 0, 0, dc_app::sim::NORTH_STEP, 0],
            gradients: vec![
                [0.0, 0.0],
                [0.5, 0.0],
                [0.0, -0.25],
                [0.0; 2],
                [0.0; 2],
                [0.0; 2],
            ],
        };
        let flags = [0, GOUGE_FLAG, 0, 0, UNCUT_FLAG, 0];
        let under = UnderCells {
            cells: [3, 2],
            z_mm: &z_mm,
            owners: &owners,
            shading: &shading,
            flags: Some(&flags),
            first_run: 3,
        };
        let rect = CellRect {
            i0: 1,
            i1: 3,
            j0: 0,
            j1: 2,
        };
        let patch = Patch::under(&under, rect).unwrap();
        assert_eq!((patch.width, patch.rows), (2, 2));
        assert_eq!(floats(&patch.heights), [1.5, 2.25, 6.0, 0.0]);
        let runs: Vec<u16> = patch
            .owners
            .as_chunks::<2>()
            .0
            .iter()
            .map(|two| u16::from_ne_bytes(*two))
            .collect();
        assert_eq!(runs, [3, 4, 4, u16::MAX]);
        assert_eq!(
            patch.classes,
            [
                dc_app::sim::EAST_STEP | GOUGE_BIT,
                0,
                dc_app::sim::NORTH_STEP | UNCUT_BIT,
                0
            ]
        );
        assert_eq!(
            floats(&patch.gradients),
            [0.5, 0.0, 0.0, -0.25, 0.0, 0.0, 0.0, 0.0]
        );
        // A table of another grid sends nothing, rather than a torn
        // picture.
        let short = UnderCells {
            z_mm: &z_mm[..4],
            ..under
        };
        assert!(Patch::under(&short, rect).is_none());
        // The shader: both faces at one cell, an open cell by the
        // threshold it is told, and nothing of the underside read
        // while the mode says one face.
        let source = include_str!("stock.wgsl");
        assert!(source.contains("return textureLoad(unders, vec2<i32>(i, j), 0).r;"));
        assert!(source.contains("height_at(i, j) - under_at(i, j) >= globals.depth.y"));
        assert!(source.contains("if !two_faced() || off_grid(i, j) {\n        return 0.0;"));
        assert!(source.contains("if !two_faced() {\n        return true;"));
        assert!(
            source
                .contains("if !two_faced() {\n        return vec2(min(a.y, b.y), max(a.y, b.y));")
        );
        for word in ["mirror", "width - ", "size.z -", "size.w -"] {
            let code: String = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect();
            assert!(
                !code.contains(word),
                "the shader turns nothing over: {word}"
            );
        }
    }
}
