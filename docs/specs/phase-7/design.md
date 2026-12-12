# Phase 7: Mesh machining — Design Spec

**Status:** accepted 2026-12-01: the maintainer reviewed it and settled
every open question (the table at the end). Written 2026-11-30. A slice
amends it in the commit that changes what it describes. Written against `main`
at `d59d3e76` (format 32).
**Functional spec:** `functional.md`
**Decision record:** ADR-0003, amended by slice 22 to record that this
phase looked for a need for solid booleans and found none; no new ADR
(open question 1)
**Surveys:** `docs/research/purecutcnc-surface-digest.md` (PureCutCNC at
`2ebab10e`; sections in brackets below). Its sections E, F, I, J and L
were compiled at second hand: the slice that ports one re-reads the
source first.

## Overview

Phase 7 adds a third kind of thing to a project beside shapes and
pictures, a **model**, and two operations that cut one. Five things
carry it.

- **Meshes and height grids in `dc-geometry`.** A triangle mesh
  (`TriMesh`) and a grid of heights over a rectangle (`HeightGrid`),
  with the one function that turns the first into the second. Every
  crate above already knows `dc-geometry`, so the project can hold a
  mesh, the generators can cut one and the simulation can compare with
  one without any new edge in the crate graph.
- **Models in the project (`dc-project`, format 33).** `Project::models`
  holds each model's geometry, embedded, with where it came from; a
  `FeatureDefinition` names a model and keeps the model's **outline** as
  its profiles, so everything that already works on a shape's outline
  (picking, snapping, moving, a Profile round it) works on a model
  unchanged. The instance's reserved `z_top_mm` and `z_bottom_mm` come
  into use.
- **Readers in `dc-import`.** STL, OBJ, 3MF and grayscale pictures in;
  a `TriMesh` or a 16-bit picture out. No I/O: bytes in, values out.
- **`dc_cam::surface`.** One **surface** abstraction with two producers
  (a mesh, a heightmap) and two questions every strategy asks of it: the
  height grid under a cutter, and the model's section at a level. Rough,
  the three finish strategies, cleanup, the slope filter and the kept
  material are ports of PureCutCNC's on top of it. The lake bed then
  cuts through the code the mesh cuts through.
- **Links, in the shells.** A model's source is a path and a
  fingerprint in the project. Reading the file is `dreamcarve-shell`'s;
  what has changed is session state in `dc-app`; applying a change is
  one `Command`. Nothing watches the file system: the window polls file
  times while it has the focus.

The gouge check is a second surface in `dc_sim::Design` and a second
flag bit in `compare`, as phase 6 left room for.

Data flow, import: file bytes → `dc_import::model::read` →
`dc_job::model::place` (a `Model`, a definition with its outline, an
instance) → `Command::AddModels`. Cutting: `dc_job::build` →
`dc_cam::generate_surface_rough` / `generate_surface_finish` →
`surface::Surface::of(project, op)` (world-space mesh or picture, the
boundary, the floor, the kept material) → strategy → `Toolpath` with a
feed on every move → `dc_gcode`, whose safety pass rebuilds the surface
from the project and checks the written program against it. Linking:
the shell stats each source → `dc_app::links` marks a model changed →
*Update* reads the file, `dc_job::model::update` builds the command.

## PureCutCNC sources

Ported from PureCutCNC at `2ebab10e`. A Rust file that transcribes a
PureCutCNC file takes the ported-file header (`AGENTS.md`). Every
winding, side and angle rule is re-derived for Y-up from the digest's
table M, not copied.

| DreamCarve module | Source | What is taken, what changes |
| --- | --- | --- |
| `dc-geometry::mesh` | `src/engine/importedMesh.ts` [A] | Positions and an index, bounds, bodies by connectivity (quantised weld at 1e-5, union-find, 64-body limit). `f64` here. Not taken: the Y negation at import and the axis swaps: the file's frame is kept and Up is a rotation, so nothing is mirrored and no winding rule is needed at import [M1, M2]. |
| `dc-geometry::heightgrid` | `finishSurfaceParallel.ts` (`buildHeightMap`, `queryHeightMapTopZ`) [C]; `constantScallopField.ts` (marching squares) [F] | Row-major square cells from the box's lowest corner, the highest surface a cell; the blend between cell centres. Changed: a cell holds the highest the surface reaches anywhere over it, not at its centre ("Sampling" below); contours run between cell corners, not centres, and their direction is derived here (what is above the level on the left), not taken from upstream's table. Not taken: the search two cells away when a blend finds no surface. |
| `dc-import::model::{stl, obj}` | `importedMesh.ts` (`parseObjMesh`) [A]; SolidCraft's `crates/io` (`read_stl`, `obj.rs`), see "A second reference" below | OBJ: `v` and `f`, fan triangulation, `a/b/c` corners, negative indices, continuation lines, a bad face skipped, a bad vertex refused: PureCutCNC's rules, which its tests hold. STL: SolidCraft's reader is the reference, since PureCutCNC leaves STL to a JavaScript library. |
| `dc-import::model::threemf` | SolidCraft's `crates/io/src/threemf.rs` | The core mesh, units, objects, components and build items. Not taken: the Production extension, and anything that reaches into SolidCraft's document or kernel crates. Checked against the published specification (ISO/IEC 25422), which is the authority where the two differ. |
| `dc-import::model::outline` | `src/import/stl.ts` (the waterline-shadow fallback), `toolpaths/silhouette.ts` [A] | The outline as the union of the mesh's triangles seen from above, by `dc_geometry::union`; paths under 1e-5 of the largest are dropped. Upstream's first choice is a solid-modelling library's projection; its fallback needs none, and here the heightgrid's mask gives the same answer for an open mesh. |
| `dc-project::model` (turn) | `importedModelTransform.ts` [A] | Rotation about X then Y, exact for quarter turns, about the box's centre. No Z turn: the instance's transform turns in plan. Signs re-derived [M4]. |
| `dc-cam::surface::slice` | `toolpaths/meshSlicing.ts` [B] | The Z-bucket index, strictly-above-and-below crossing, chaining with the two-way walk, endpoint stitching, open chains counted and never closed. |
| `dc-cam::surface::section` | `toolpaths/modelSection.ts` [J.6] | The closed section just above a level, decimated with the deviation measured, the cumulative keep-out top-down, the open-mesh fallback to the outline. Added: a heightmap's section, from its grid ("Sections" below). |
| `dc-cam::surface::drop` | `finishSurfaceParallel.ts` (`safeToolTipZAt`, `queryHeightMapTopZ`, `chooseHeightMapCellSize`) [C] | The window of cells under the cutter and the highest tip position that clears them, for a ball, a V and a flat. Added: the tapered ball nose; the distance to a cell's nearest point; a floor outside the model. |
| `dc-cam::surface::parallel` | `finishSurfaceParallel.ts`, `surfacePathCliffs.ts` [D] | Scanlines in a turned frame, even-odd intervals, samples, the per-point chain (floor split, drop, unmachinable split, floor clamp, cliff refinement, kept-material split), nearest-end ordering, keep-down links with their cushion. Added: one-way passes for Climb and Conventional; collinear points merged within 0.001 mm. |
| `dc-cam::surface::waterline` | `finishSurfaceWaterline.ts`, `finishSurface.ts` (levels, critical floors) [E] | Levels, flats as levels, cumulative sections offset by the tool, projection to contact, adaptive bands and tip stacks with their budgets, column ordering, ring direction by side. |
| `dc-cam::surface::{field, constant_scallop}` | `constantScallopField.ts`, `finishSurfaceConstantScallop.ts` [F] | The geodesic distance field on the cutter-location grid (Dijkstra, 16 neighbours), marching squares at multiples of the spacing, lifting, nearest-point ordering. |
| `dc-cam::surface::slope` | `finishSurfaceSlope.ts` [F2] | Slope of the cutter-location surface, the mask as merged rectangles, the domain check for points and links. |
| `dc-cam::surface::scallop` | `scallopHeight.ts` [G] | Both formulas and their ranges. Extended to the tapered ball nose by its tip radius. |
| `dc-cam::surface::rough` | `surfaceStepdown3d.ts`, `roughSurface.ts` [H] | Levels with flats, the envelope, the per-level clearable region with the shadow above, the vertex budget, greedy regions, links inside the eroded region. The clearing itself is DreamCarve's Pocket code, a level at a time. Not taken: seeded offset, trochoidal, corner options (functional open question 11). |
| `dc-cam::surface::cleanup` | `finishSurfaceCleanup.ts` [I] | Walls and floors of the terraces at their final level. An option of Surface Finish here. |
| `dc-cam::surface::kept` | `retainedMaterial.ts`, `modelProtection.ts` [J] | The exact cutter-body test against standing material (`profileZ`, 32 samples a radius), `split_polyline`, `segment_is_clear`, the depth floor under a point. Simplified: DreamCarve has no add and subtract features, so standing material is one band, the keep-out shapes at the stock top, and the floor comes from Pockets ("Kept material" below). |

Not ported: STEP; the solid-modelling projection and preview; model
export; the top-view picture's renderer (rewritten on the heightgrid);
clamps; `feedScale` (a move here carries its feed).

### A second reference: SolidCraft's readers

SolidCraft (`tangency-labs/solidcraft`, MIT OR Apache-2.0) reads STL,
OBJ and 3MF in its `solidcraft-io` crate. Slices 3 and 4 read it before
writing, as every slice reads PureCutCNC, and port from it at a commit
the slice records. A file ported from it keeps SolidCraft's copyright
line as its source states it, adds DreamCarve's and a modification
notice naming the source path, and slice 3 adds SolidCraft to `NOTICE`
and a line to `AGENTS.md` naming it as the reference for these three
readers only. Its name and marks are under a separate brand licence and
are not used.

It is a reference and not a dependency: `solidcraft-io` is not
published, and it depends on SolidCraft's kernel, document and sketch
crates and on PDF, glTF and PGP libraries.

**SolidCore is not a dependency in this phase** (surveyed 2026-12-01;
the maintainer agreed). It is a B-rep and NURBS kernel: it has no STL,
OBJ or 3MF reader, no mesh slicing, no outline of a mesh, no height
grid and no CAM. Its mesh type offers welding, a closed test and volume
only, which does not justify a 448 000-line crate whose README calls
its API experimental. It stays the candidate for STEP after 1.0
(`solidcore-step` and `solidcore-tess`, unpublished today), as
`docs/plan.md` says.

Designed here, with no upstream: heightmap models and their
sections; conservative sampling; the tapered ball nose; feeds on
descents (S26); the boundary choices; sources, fingerprints and update;
the gouge check; the surface rules of the safety pass.

## Data model

### dc-geometry

```rust
// dc_geometry::mesh
/// Triangles in millimetres. No normals: a face's side is its winding,
/// counter-clockwise seen from outside.
pub struct TriMesh { /* positions: Vec<Point3>, triangles: Vec<[u32; 3]>, bounds: Box3 */ }
pub const MAX_TRIANGLES: usize = 2_000_000;
pub const MAX_BODIES: usize = 64;
impl TriMesh {
    pub fn new(positions: Vec<Point3>, triangles: Vec<[u32; 3]>) -> Result<Self, GeometryError>;
    pub fn concat(meshes: &[TriMesh]) -> Result<Self, GeometryError>;  // nothing welded
    pub fn positions(&self) -> &[Point3];
    pub fn triangles(&self) -> &[[u32; 3]];
    pub fn corners(&self) -> impl Iterator<Item = [Point3; 3]>;
    pub fn bounds(&self) -> Box3;
    pub fn body_count(&self) -> usize;                    // by connectivity, however many
    pub fn bodies(&self) -> Vec<TriMesh>;                 // one when over MAX_BODIES
    pub fn map(&self, f: &Affine3) -> Result<TriMesh, GeometryError>; // reverses winding when f mirrors
    pub fn key(&self) -> u64;                             // FNV-1a of the buffers
    pub fn has_overhang(&self) -> bool;                   // a face that looks down from above the lowest level
}
pub struct Box3 { pub min: Point3, pub max: Point3 }      // centre, plan, height_mm

// dc_geometry::affine3
pub struct Affine3 { /* 3 × 4, f64 */ }
impl Affine3 {
    pub const IDENTITY: Affine3;
    pub const fn from_rows(rows: [[f64; 4]; 3]) -> Self;
    pub const fn rows(self) -> [[f64; 4]; 3];
    pub const fn translate(dx_mm: f64, dy_mm: f64, dz_mm: f64) -> Self;
    pub const fn scale(sx: f64, sy: f64, sz: f64) -> Self;
    pub fn rotate_x(angle_deg: f64) -> Self;              // +Y towards +Z; exact for quarter turns
    pub fn rotate_y(angle_deg: f64) -> Self;              // +Z towards +X; exact for quarter turns
    pub fn from_plan(plan: Transform) -> Self;            // an instance's transform, Z kept
    pub fn then(self, next: Affine3) -> Self;             // self first, as Transform::then
    pub fn about(self, centre: Point3) -> Self;
    pub fn apply(self, p: Point3) -> Point3;
    pub fn determinant(self) -> f64;
    pub fn mirrors(self) -> bool;                         // determinant < 0
}

// dc_geometry::heightgrid
/// Heights over a rectangle. Cell (i, j) covers [x0 + i·c, x0 + (i+1)·c)
/// × [y0 + j·c, y0 + (j+1)·c), row 0 at the lowest Y. `None` where the
/// model has no surface.
pub struct HeightGrid { /* origin: Point, cell_mm, nx, ny, z_mm: Vec<f64> (NaN = none) */ }
pub const MAX_GRID_CELLS: usize = 1 << 24;
impl HeightGrid {
    pub fn of_mesh(mesh: &TriMesh, area: Rect, cell_mm: f64) -> Result<Self, GeometryError>;
    pub fn from_fn(area: Rect, cell_mm: f64, f: impl Fn(Rect) -> Option<f64>) -> Result<Self, GeometryError>;
    pub fn origin(&self) -> Point;
    pub fn cell_mm(&self) -> f64;
    pub fn nx(&self) -> u32;
    pub fn ny(&self) -> u32;
    pub fn cell_rect(&self, i: u32, j: u32) -> Rect;
    pub fn cell_at(&self, p: Point) -> Option<(u32, u32)>;
    pub fn z_mm(&self, i: u32, j: u32) -> Option<f64>;
    pub fn top_at(&self, p: Point) -> Option<f64>;        // bilinear over the cells that have a surface
    pub fn mask(&self) -> Result<Vec<Region>, GeometryError>;        // the cells that have one, as outlines
    pub fn contours(&self, z_mm: f64) -> Result<Vec<Contour>, GeometryError>; // where the surface is at or above z
}

// dc_geometry::digest (moved from dc-sim, which still exports it)
pub struct Digest;                                        // new, bytes, u64, f64, point3, finish
```

`Point3` exists. `Affine3` and `Box3` have no dependency. As built in
slice 1:

- **What a constructor refuses is an error, not a panic**
  (`GeometryError::Mesh…` and `Grid…`): a mesh with no triangle, over
  `MAX_TRIANGLES`, with a position that is not finite or an index out
  of range; a map that takes a position out of the finite range; a grid
  with a cell that is not a positive size, an area that is not a finite
  rectangle, more than `MAX_GRID_CELLS` cells (a stop against a slip,
  far above `MAX_SURFACE_CELLS`, which is the limit with a warning), or
  a height from `from_fn` that is not finite. Magnitudes are bounded
  where a file is read, not here: a mesh in its file's frame may be far
  from its origin.
- **`bodies` returns the mesh whole over `MAX_BODIES`; `body_count` is
  what the note says.** Bodies come in the order of their first
  triangles and keep their positions' order.
- **`has_overhang`** is a face whose normal leans more than a twentieth
  of a degree below the horizontal and which reaches above the mesh's
  lowest level (a millionth of its height, 10⁻⁶ mm at least). So a
  solid standing on a flat underside has none, and a mushroom, a ball
  and a cone on its point have. "Over another face's shadow" would not
  do: nothing lies under a mushroom's cap beside its stem.
- **`contours` is marching squares on the cells' corners**, a corner as
  high as the highest cell at it, so that an outline contains every
  cell at or above the level and is never inside the model; between
  cell centres, as upstream's runs, it would pass through the cells at
  a wall and through a flat that is exactly at the level. It passes the
  cells by under one cell, and a gap under two cells wide closes. A
  cell with no surface is below every level, and an outline beside one
  runs along the cell edges. Loops are closed and come as `Contour`s,
  holes among them, for `nest`. The constant scallop field (slice 17)
  has cells that take no part and so open chains: it shares the walk of
  a square, not this function.
- **`mask` and `contours` build their outlines without `Contour::new`'s
  self-intersection test**, because an outline along cell edges can
  touch itself at a corner where two cells meet diagonally. What
  offsets one (the outline, grown by half a cell) parts it there.
- **`top_at` is an estimate and can be below the model**; what must
  clear the model reads `z_mm`.

### dc-project (format 33)

```rust
id_type!(ModelId);                                        // "m1"

pub struct Project { /* … */ pub models: Vec<Model>, /* after `bitmaps` */ }

pub struct Model {
    pub id: ModelId,
    pub name: String,
    /// Where it came from. None for a model whose file was never on disk.
    pub source: Option<ModelSource>,
    pub shape: ModelShape,
}
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelShape { Mesh(MeshModel), Heightmap(HeightmapModel) }

pub struct ModelSource {
    /// Relative to the project file, with `/`, when the file is beside
    /// or below it; absolute otherwise.
    pub path: String,
    pub bytes: u64,
    pub fnv1a_64: String,                                 // 16 hex digits, of the file's bytes
    /// Which body of the file: a 3MF build item's index, or the body's
    /// order in an STL or OBJ.
    pub body: u32,
    pub follow: bool,                                     // functional 139
}

pub struct MeshModel {
    pub units: MeshUnits,                                 // Mm | Inch: what the stored numbers are
    pub up: UpAxis,                                       // Z | Y | X
    pub flipped: bool,
    pub turn_x_deg: f64, pub turn_y_deg: f64,
    /// The file's vertices and triangles as read: little-endian f32
    /// triples and u32 triples in base64. An STL's and an OBJ's are
    /// untouched; a 3MF's are already in millimetres and placed by
    /// their build item, and its `units` is `Mm`. `units`, `up`,
    /// `flipped` and the turns are applied when the mesh is loaded.
    pub data: Arc<MeshData>,
}
pub struct MeshData { /* vertices_base64, triangles_base64, a memo */ }
impl MeshData {
    pub fn new(vertices_base64: String, triangles_base64: String) -> Self;
    pub fn from_buffers(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Self;
    pub fn vertices_base64(&self) -> &str;
    pub fn triangles_base64(&self) -> &str;
    pub fn buffers(&self) -> Result<MeshBuffers, ModelError>;     // (Vec<[f32; 3]>, Vec<[u32; 3]>)
    pub fn counts(&self) -> Result<MeshCounts, ModelError>;       // checked once a payload
    pub fn key(&self) -> u64;                                     // once a payload
}

pub struct HeightmapModel {
    pub width_mm: f64, pub height_mm: f64,                // the footprint, definition space
    pub white_is_high: bool,
    pub gamma: f64,                                       // MIN_GAMMA..=MAX_GAMMA (0.1 to 10); 1 = linear
    pub smoothing_px: f64,                                // 0..=MAX_SMOOTHING_PX (50)
    /// The values black and white stood for in a 32-bit source, for the
    /// Inspector to show; they change no height.
    pub value_range: Option<(f64, f64)>,
    /// An 8- or 16-bit grayscale PNG in base64, top row at the highest Y.
    /// Whatever the source's format, this is what is kept.
    pub picture: Arc<PictureData>,
}
pub struct PictureData { /* png_base64, a memo */ }
impl PictureData {
    pub fn new(png_base64: String) -> Self;
    pub fn png_base64(&self) -> &str;
    pub fn header(&self) -> Result<BitmapHeader, ModelError>;     // checked once a payload
    pub fn key(&self) -> u64;
}

impl Model {
    /// The model in definition space: millimetres, Y-up, Z from 0 at its
    /// lowest point. A mesh keeps the file's X and Y origin.
    pub fn local_mesh(&self) -> Result<Option<TriMesh>, LoadError>;
    pub fn local_heights(&self) -> Result<Option<HeightSamples>, LoadError>; // smoothed, curve applied, 0..=1
    pub fn natural_height_mm(&self) -> Result<f64, LoadError>;             // a heightmap's is 1
    pub fn key(&self) -> u64;                             // what generation digests
}
/// A heightmap's heights over its footprint, top row first.
pub struct HeightSamples { pub width_px: u32, pub height_px: u32, pub width_mm: f64, pub height_mm: f64,
                           pub height_fractions: Vec<f64> }
impl HeightSamples {
    pub fn at(&self, p: Point) -> Option<f64>;            // bilinear between pixel middles; None outside
    pub fn sample(&self, i: u32, j: u32) -> Option<f64>;
}

pub struct FeatureDefinition { /* … */ pub model: Option<ModelId> }   // its `profiles` are the outline
```

- **Why the file's own vertices are stored.** Units, Up and Turn stay
  editable and exact, and an update replaces two strings and nothing
  else. `f32` is the files' own precision (STL is `f32`).
- **`Arc`.** `History` keeps whole projects; a 2-million-triangle model
  is 48 MB of text. The payloads are shared between snapshots, and
  serde's `rc` feature writes them in place. `Model::key` is computed
  once per payload and cached beside it.

As built in slice 2:

- **The payloads' fields are private**, with `new`, `from_buffers` and
  readers, because each carries a memo (a `OnceLock`, not saved and no
  part of its equality) of two things worked out from it once: its key,
  a hash of the stored text, and whether it can be read
  (`MeshData::counts`, `PictureData::header`). Validation asks the
  second on every load, save and edit, and a 2-million-triangle mesh is
  decoded for it once. A payload is `Eq`, so two `Arc`s of one compare
  by pointer. `Model::key` digests the payload's key with the settings
  beside it, and not the id, the name or the source.
- **`HeightSamples`, where the draft had `Heights16`.** The heights are
  `f64` fractions of the model's height, because a curve and a
  smoothing applied to 16-bit samples and rounded back would lose
  levels. It carries the footprint, and `at` answers a point of
  definition space: a pixel's own height at its middle, the blend of
  the four round it between middles, the nearest middles within half a
  pixel of the edge.
- **What `local_heights` applies**, in order, to the brightness (0
  black, 1 white): the smoothing, a Gaussian whose standard deviation
  is `smoothing_px`, summed to three deviations along the rows and then
  the columns, the pixels at an edge standing in for those beyond it;
  the curve, the brightness raised to `gamma`; and `1 − height` when
  `white_is_high` is false.
- **The smoothing's work is bounded.** A `.dcv` is untrusted input, and
  a blur costs pixels × reach. `smoothing_px` is held to
  `MAX_SMOOTHING_PX` (50) and `gamma` to `MIN_GAMMA..=MAX_GAMMA` (0.1 to
  10), by validation (`heightmap_smoothing_range`,
  `heightmap_gamma_range`) and again by `local_heights`, which refuses
  a value outside them (`ModelError::Setting`) before it decodes the
  picture, since a model can be read without validation having run.
  The blur stays two passes of at most 301 taps (three deviations of
  50 pixels each way), so the largest picture costs at most 8192² × 2 ×
  301 multiply-adds. Sizes read from a file are checked before what
  they size: a mesh's text length against `MAX_TRIANGLES` before it is
  decoded, a picture's header against `MAX_BITMAP_SIDE_PX` before its
  image data is, and the buffer of heights is reserved fallibly.
- **`local_mesh` refuses a turn that is not a finite number** itself:
  `Affine3::rotate_x` takes NaN for a quarter turn.
- **A stored model that cannot be read is validation's
  `model_unreadable`, not a failure to load**, so `check` names it
  beside everything else. `LoadError::Model { id, reason: ModelError }`
  is what `local_mesh`, `local_heights` and `natural_height_mm` fail
  with. A mesh is held to `MAX_TRIANGLES` by the length of its text
  before any of it is decoded, and a picture to `MAX_BITMAP_SIDE_PX`
  and to 8- or 16-bit grayscale by its header.
- **Placement.** The instance's `Transform` places and scales the model
  in plan. `z_top_mm` and `z_bottom_mm` (heights from the stock's
  bottom, both required on an instance of a model) place and scale it
  in Z: local `z ∈ [0, h]` maps to `[z_bottom, z_top]`. The Inspector's
  *Top* is `thickness − z_top_mm`; its lock holds the plan scale and the
  Z scale equal and is the Inspector's own state, on when they agree. A
  heightmap has `h = 1`, so White at and Black at are the two fields,
  swapped by `white_is_high` (amended 2026-12-09: the fields are Top,
  Depth `z_top_mm − z_bottom_mm` and Invert `!white_is_high`; the file
  is unchanged). `SetStock` keeps every model's Top when
  the thickness changes.
- **The outline** is computed by `dc_job::model` when a model is added,
  turned or updated, and stored as the definition's `profiles`, largest
  first. It is derived data that is saved, as a drawn shape's outline is
  (ADR-0006), so no reader has to load a mesh to draw or pick.

```rust
pub enum Operation { /* … */ SurfaceRough(SurfaceRoughOp), SurfaceFinish(SurfaceFinishOp) }

pub struct SurfaceRoughOp {
    pub id: OperationId, pub name: String, pub enabled: bool,
    pub targets: Vec<InstanceId>,                         // instances of models
    pub tool: ToolId,
    pub step_down_mm: Option<f64>, pub step_over_fraction: Option<f64>,     // None: the tool's
    pub clearance: ClearanceStrategy,                     // a raster's angle is in it
    pub direction: CutDirection, pub order: SurfaceOrder,                   // ByArea | ByLevel
    pub leave_radial_mm: f64, pub leave_axial_mm: f64,
    pub entry: Entry,
    pub boundary: Boundary,
    pub safe_z_mm: f64,
}
pub struct SurfaceFinishOp {
    /* id, name, enabled, targets, tool as above; safe_z_mm last */
    pub strategy: FinishStrategy,                         // Parallel | Waterline | ConstantScallop
    pub scallop_height_mm: Option<f64>,                   // None by default: the stepover spaces
    pub step_over_fraction: Option<f64>, pub step_down_mm: Option<f64>,
    pub angle_deg: f64,                                   // counter-clockwise from +X
    pub direction: FinishDirection,                       // Conventional | Climb | BothWays
    pub leave_mm: f64,
    pub slope_min_deg: Option<f64>, pub slope_max_deg: Option<f64>,
    pub adaptive: bool,                                   // Waterline
    pub cleanup: Option<Cleanup>,                         // { walls: bool, floors: bool }
    pub boundary: Boundary,
}
#[serde(rename_all = "snake_case")]                       // "to_model_edge", "around_model", { "shapes": { … } }
pub enum Boundary { ToModelEdge, AroundModel, WholeStock, Shapes { within: Vec<InstanceId>, keep_out: Vec<InstanceId> } }
```

Neither kind has `through_cut_allowance_mm` or a depth:
`Operation::depth_mm` and `cut_depth_mm` answer `None` for them, and
`through_cut_allowance_mm` 0, since neither cuts below the stock bottom.
As built in slice 2: a Surface Rough has no `raster_angle_deg`, because
`ClearanceStrategy::Raster` holds the angle and two would disagree; both
structs keep the other operations' field order (targets, tool, the
settings, `safe_z_mm` last); and `Boundary` is tagged externally, as
`docs/rust-guidelines.md` has every enum with a unit variant, where the
draft tagged it by `kind`.

**Migration.** `v32_to_v33` adds `models: []` after `bitmaps` and
nothing else: `model` on a definition is absent when `None`. Fixture
`tests/fixtures/dcv/v33/relief.dcv` (a 12-triangle mesh and a 4 × 4
heightmap, a rough and a finish).

**Validation**, new `Problem`s. Errors: `model_unknown` (a definition
names none), `model_unreadable` (buffers that do not decode, an index
out of range, over `MAX_TRIANGLES`), `model_without_heights` (an
instance of a model without both Z fields, or with top not above
bottom), `heightmap_not_grayscale`, `surface_target_not_model`,
`surface_no_targets`, `surface_scallop_out_of_range`,
`surface_slope_invalid`, `surface_leave_exceeds_model`,
`boundary_shape_open`, `model_in_shape_command` (a model's definition in
a boolean, an offset or a node edit). Warnings: `model_above_stock`,
`model_below_stock`.

As built in slice 2:

- **`duplicate_model_id`** is one more error, as a bitmap's is.
- **`heightmap_smoothing_range`** (a `smoothing_px` below 0 or above
  50) and **`heightmap_gamma_range`** (a `gamma` outside 0.1 to 10) are
  errors; either that is not a number is `non_finite`, as every value
  is, which also keeps it out of a saved file.
- **`model_unreadable`** is also a mesh with no triangle or a position
  that is not finite, and a picture that is not a PNG or has a side of
  0 or above `MAX_BITMAP_SIDE_PX`. It carries which of the model's
  fields holds the geometry, `data` or `picture`.
- **`model_without_heights`** takes the place, for an instance of a
  model, of the range error a shape's top below its bottom is.
- **`model_in_shape_command` is found in a project as a model's
  definition that holds a `shape`**, which is what any of those
  commands would leave. It carries what was asked in words (`command`),
  so that the commands of slice 7 refuse with the same problem.
- **The surface operations' checks that depend on what they cut wait
  until the operation is enabled**, as every other kind's do: no
  model, a target that is not a model, a leave above the model, an open
  boundary shape. A boundary shape that does not exist is
  `dangling_instance` whether enabled or not, and one that is
  construction geometry `construction_targeted`.
- **`surface_leave_exceeds_model`** compares a Surface Rough's
  `leave_axial_mm` and a Surface Finish's `leave_mm` with each target's
  height as placed, `z_top_mm − z_bottom_mm`, and names the first it is
  more than. Equal is allowed.
- **`surface_scallop_out_of_range`** knows the ball of a ball nose
  (half its diameter) and of a tapered ball nose (its tip). On any
  other cutter only a height of 0 or less is refused; slice 11 says
  what a scallop height means for one.
- **`surface_slope_invalid`** is either end outside 0 to 90, or the
  least above the greatest. Equal ends are a range.
- **A Surface Rough with no step-down takes its tool's**, which is then
  required; a Surface Finish only when it is a Waterline.

**Until their generators are built**, `dc_cam::generate_surface_rough`
and `generate_surface_finish` return `CamError::SurfaceNotBuilt`, which
`dc_job::build` reports on the operation like any generation error, so
a project with an enabled surface operation exports nothing. The safety
pass's material for either kind is `Unresolved` (slice 12), the
simulation's design asks nothing of them (slice 19), and `dc-app` knows
them as two `Kind`s that are listed by name, have no editor rows and are
not in `Kind::ALL`, the Add menu's list (slices 10 and 11).

### dc-import

```rust
// dc_import::model
pub enum ModelFormat { Stl, Obj, ThreeMf, Png, Jpeg, Tiff }
pub fn sniff(name: &str, head: &[u8]) -> Option<ModelFormat>;
pub struct MeshFile { pub bodies: Vec<MeshBody>, pub units: Option<MeshUnits>, pub notes: Vec<ImportWarning> }
pub struct MeshBody { pub name: Option<String>, pub mesh_f32: RawMesh, pub placement: Option<Affine3> }
pub fn read_mesh(bytes: &[u8], format: ModelFormat) -> Result<MeshFile, ImportError>;
pub struct Gray16 { pub width_px: u32, pub height_px: u32, pub samples: Vec<u16> }   // top row first
pub struct HeightsFile { pub picture: Gray16, pub value_range: Option<(f64, f64)>, pub notes: Vec<ImportWarning> }
pub fn read_heights(bytes: &[u8], format: ModelFormat) -> Result<HeightsFile, ImportError>;
pub fn outline(mesh: &TriMesh, tolerance_mm: f64) -> Result<Vec<Polyline>, ImportError>;   // closed, CCW, largest first
pub fn outline_of_rect(width_mm: f64, height_mm: f64) -> Polyline;                     // a heightmap's
```

`RawMesh` is the file's numbers as `f32`, which is what `MeshData`
stores. A 3MF's vertices are scaled from its unit to millimetres and
moved by their build item's transform at read, so `MeshFile::units` is
`Some(Mm)` for one and a stored mesh is always in the file's world
frame.

As built (slices 3 and 4): `RawMesh` keeps its positions and triangles
private behind `positions()`, `triangles()` and `tri_mesh()`, and
`RawMesh::new` checks what `TriMesh::new` checks, so a body is always a
mesh. `MeshBody::placement` is the build item's transform in
millimetres as a record: it is already applied to the body's
positions. `MeshUnits` (`Mm`, `Inch`) is declared in
`dc_import::model` until slice 6 joins it to format 33's. An STL's and
an OBJ's bodies are the mesh's separate pieces
(`TriMesh::bodies`); positions no triangle names are dropped. Refusals
are `ImportError::{MeshUnreadable, MeshLine, MeshElement, MeshTooLarge,
MeshPackageTooLarge, MeshTooManyExtensions, NotAMesh, MeshGeometry}` and notes
`ImportWarning::{MeshFacesSkipped, MeshTooManyBodies,
MeshExtensionIgnored, MeshMaterialsIgnored, MeshBuildItemEmpty}`.

As built (slice 5): `Gray16` is declared in `dc_import::model`, rows
from the picture's top as `dc_project::Grayscale`'s are. `outline`
returns a `Result`: a mesh that covers no area from above is
`ImportError::MeshNoOutline`, not an empty list. `read_heights` adds
`ImportError::{NotAPicture, HeightsFlat}` and
`ImportWarning::HeightsNoData`; a picture it cannot read is the
bitmap's `ImageTooLarge` or `ImageDecode`, and its colour and alpha
notes are the bitmap's `ImageColourConverted` and
`ImageAlphaFlattened`. The `tiff` crate's features are `lzw` and
`deflate` alone.

### dc-cam

```rust
pub fn generate_surface_rough(project: &Project, op: &SurfaceRoughOp) -> Result<(Toolpath, Vec<Warning>), CamError>;
pub fn generate_surface_finish(project: &Project, op: &SurfaceFinishOp) -> Result<(Toolpath, Vec<Warning>), CamError>;

// dc_cam::surface — public so dc-gcode's safety pass and dc-job's design surface build the same thing
pub struct Surface { /* shape, area, floor_z_mm, top_z_mm, domain, kept */ }
impl Surface {
    pub fn of_rough(project: &Project, op: &SurfaceRoughOp) -> Result<Self, CamError>;
    pub fn of_finish(project: &Project, op: &SurfaceFinishOp) -> Result<Self, CamError>;
    pub fn grid(&self, cell_mm: f64) -> Result<(HeightGrid, Option<Warning>), CamError>;
    pub fn section(&self, z_mm: f64, tolerance_mm: f64) -> Section;
    pub fn domain(&self) -> &[Region];                    // where the tool's centre may cut
    pub fn floor_at(&self, p: Point) -> f64;
    pub fn kept(&self) -> &Kept;
}
pub struct Section { pub regions: Vec<Region>, pub deviation_mm: f64, pub open_chains: usize }
pub enum Tip { Flat { radius_mm: f64 }, Ball { radius_mm: f64 }, Profile { profile: BitProfile, radius_mm: f64 } }
impl Tip {
    pub fn of(tool: &Tool) -> Result<Self, CamError>;
    pub fn height_mm(&self, d_mm: f64) -> Option<f64>;
    pub fn scallop_radius_mm(&self) -> Option<f64>;       // a ball's, a tapered ball nose's tip
}
/// The highest tip height at `p` at which no part of the tip is below the grid.
pub fn drop_tip_mm(grid: &HeightGrid, tip: &Tip, p: Point) -> Option<f64>;
/// The feed of a cutting move from `a` to `b` (S26).
pub fn descent_feed_mm_min(a: Point3, b: Point3, feed_mm_min: f64, plunge_mm_min: f64) -> f64;
```

New `Warning`s (codes as written): `surface_open_mesh`,
`surface_sampling_reduced { asked_mm, used_mm }`, `surface_slope_empty`,
`surface_no_depth`, `surface_floor_collapsed { z_mm }`,
`surface_refinement_coarsened`, `surface_refinement_truncated`,
`surface_below_stock`, `surface_beyond_flute { by_mm }`,
`surface_finish_outside_rough`. `surface_slope_empty` carries the
range as read, `{ slope_min_deg, slope_max_deg }`. New `CamError`s:
`SurfaceSlopeInvalid` and `SurfaceSlopeTooComplex { limit }` (slice 15,
"The slope range"), `SurfaceTooDense {
z_mm, vertices, budget }`, `ScallopSpacingTooFine { spacing_mm, cell_mm
}`, `SurfaceEmptyBoundary`. (`SurfaceNoLevels` was an error until
2026-12-06; it is the warning `surface_no_room`, below, with
`surface_frees_model`.)

As built in slice 8 (`dc_cam::surface`, a public module; the listing
above is the draft, and where the two differ this is what the code
has):

```rust
impl Surface {
    pub fn of_rough(project: &Project, op: &SurfaceRoughOp) -> Result<Self, CamError>;
    pub fn of_finish(project: &Project, op: &SurfaceFinishOp) -> Result<Self, CamError>;
    pub fn op(&self) -> &OperationId;
    pub fn tip(&self) -> &Tip;                            // a rough's is flat, whatever its cutter
    pub fn outline(&self) -> &[Region];                   // the targets', united
    pub fn domain(&self) -> &[Region];
    pub fn area(&self) -> Rect;                           // the domain's box grown by R: what every grid covers
    pub fn floor_z_mm(&self) -> f64;
    pub fn stock_top_z_mm(&self) -> f64;
    pub fn model_top_z_mm(&self) -> f64;
    pub fn floor_at(&self, p: Point) -> f64;
    pub fn kept(&self) -> &Kept;
    pub fn warnings(&self) -> &[Warning];                 // surface_no_depth
    pub fn grid(&self, asked_cell_mm: f64) -> Result<(HeightGrid, Option<Warning>), CamError>;       // what a strategy sees
    pub fn model_grid(&self, asked_cell_mm: f64) -> Result<(HeightGrid, Option<Warning>), CamError>; // the models alone
    pub fn sections(&self, asked_cell_mm: f64) -> Result<(Sections<'_>, Option<Warning>), CamError>;
}
impl Sections<'_> {
    pub fn at(&self, z_mm: f64, tolerance_mm: f64, budget: usize) -> Result<Section, CamError>;
    pub fn cell_mm(&self) -> Option<f64>;                 // the heightmaps' grid; None for meshes alone
}
pub struct Section { pub regions: Vec<Region>, pub deviation_mm: f64, pub open_chains: usize, pub warnings: Vec<Warning> }
pub const ROUGH_SECTION_BUDGET: usize = 50_000;
pub const WATERLINE_SECTION_BUDGET: usize = 12_000;
pub fn slice_decimation_tolerance_mm(radius_mm: f64) -> f64;       // 0.01 R, from 0.002 to 0.02
impl Tip {
    pub fn of(tool: &Tool) -> Result<Self, CamError>;
    pub const fn flat(radius_mm: f64) -> Self;
    pub const fn radius_mm(&self) -> f64;
    pub fn height_mm(&self, d_mm: f64) -> Option<f64>;    // None past the radius
    pub const fn scallop_radius_mm(&self) -> Option<f64>;
}
pub const MAX_SURFACE_CELLS: usize = 4_000_000;
pub const MIN_SURFACE_CELL_MM: f64 = 0.02;
pub fn asked_cell_mm(radius_mm: f64, spacing_mm: f64) -> f64;
pub fn limited_cell_mm(area: Rect, asked_mm: f64) -> f64;
pub fn drop_tip_mm(grid: &HeightGrid, tip: &Tip, p: Point) -> Option<f64>;
pub fn descent_feed_mm_min(a: Point3, b: Point3, feed_mm_min: f64, plunge_mm_min: f64) -> f64;
pub const KEPT_CONTACT_TOLERANCE_MM: f64 = 0.002;
impl Kept {
    pub fn new(tip: Tip, top_z_mm: f64, columns: &[Region], within: Option<&[Region]>) -> Self;
    pub fn none(tip: Tip, top_z_mm: f64) -> Self;
    pub fn holds(&self, p: Point) -> bool;
    pub fn distance_mm(&self, p: Point) -> Option<f64>;
    pub fn required_tip_mm(&self, p: Point) -> Option<f64>;
    pub fn clear_at(&self, tip: Point3) -> bool;
    pub fn segment_is_clear(&self, from: Point3, to: Point3) -> bool;
    pub fn split_polyline(&self, points: &[Point3], closed: bool, emitted_z: Option<&dyn Fn(Point) -> f64>) -> Vec<KeptRun>;
}
pub struct SliceIndex;                                    // new(&TriMesh), slice(z_mm) -> Slice
pub struct Slice { pub polygons: Vec<Vec<Point>>, pub segments: usize, pub open_chains: usize }
// dc_cam::surface::scallop
pub fn scallop_height_to_spacing_mm(radius_mm: f64, height_mm: f64) -> Option<f64>;
pub fn spacing_to_scallop_height_mm(radius_mm: f64, spacing_mm: f64) -> Option<f64>;
pub fn scallop_spacing_mm(tip: &Tip, height_mm: f64) -> Option<f64>;
pub fn waterline_step_down_mm(spacing_mm: f64, slope_min_deg: Option<f64>) -> f64;
```

- **A section is asked of `Sections`, not of `Surface`**, because a
  heightmap's section is read from a grid and a grid has a cell: the
  generator makes `surface.sections(cell)` once and asks it for each
  level. The budget is an argument, since rough and waterline have
  different ones, and the answer is a `Result`, since a level over its
  budget is an error. A `Section` carries the warnings its making
  raised (`surface_open_mesh`, `surface_sampling_reduced`), and a
  `Surface` the one its making raised (`surface_no_depth`): the
  generator passes both on.
- **The three warnings name their operation**, as every warning of an
  operation does: `SurfaceOpenMesh { op }`, `SurfaceSamplingReduced {
  op, asked_mm, used_mm }`, `SurfaceNoDepth { op, floor_z_mm, top_z_mm
  }`. `SurfaceTooDense` and `SurfaceEmptyBoundary` name it too.
- **Five more errors**, for what the generator must refuse whatever
  validation said: `SurfaceCutter { tool, tool_id, cutter, problem }` (a
  drill or an engraving bit, which have no shape to follow a surface
  with, and a tapered ball nose with a value unset), `SurfaceRoughCutter`
  (a rough takes an end mill or a ball nose only), `SurfaceNoTargets`,
  `SurfaceTarget { op, instance, problem }` (not a model, a model the
  project has not, no heights, a model with no height of its own, a
  transform that cannot be undone, geometry that cannot be read) and
  `SurfaceLeave { op, field, leave_mm }` (a leave below 0).
- **`model_grid`** is the models with no floor and no clamp: what
  `dc-job`'s design surface asks the simulation to keep (slice 19).
- **No cache of grids yet**: `Surface` is a value and makes a grid when
  asked. The generators of slices 10 and 11 ask once and keep what they
  get; a cache "inside the call" is theirs to add if they come to ask
  twice.

As built in slice 11 (`dc_cam::surface::{parallel, refined}`; `cliffs`
at first, which `refined` and `Probe::follow` took the place of):

- **Two more warnings.** `surface_beyond_flute { flute_length_mm, by_mm
  }`, for a tapered ball nose, the one cutter that records a flute
  length: its tip goes deeper below the stock top than its flutes are
  long. The stock top is what it is measured from, since stock may
  stand that high beside the cut whatever the model's own top is. And
  `surface_scallop_not_used { scallop_height_mm, ball_height_mm,
  spacing_mm }`, which is not in the draft's list: a scallop height
  that is set and does not set the spacing is said, never passed over
  ("Surface Finish: Parallel" below).
- **Four more errors.** `SurfaceOptionNotBuilt { op, name, option }`
  for a slope range or a cleanup until slices 15 and 18 build them
  (slice 18 adds `SurfaceCleanupCutter` for a cleanup its tool cannot
  cut; `SurfaceOptionNotBuilt` was removed after the merge of slices
  17 and 18, once nothing raised it) (the
  other two strategies are `SurfaceNotBuilt`, with the strategy in its
  `kind`); `SurfaceScallopOutOfRange { op, scallop_height_mm,
  ball_radius_mm }`, validation's `surface_scallop_out_of_range` as the
  generator refuses it; `SurfaceAngle` for an angle that is not a
  number; and `SurfaceTooFine { op, what, count, limit }`, with `what`
  one of `passes`, `heights along its passes`, `toolpath points` and
  `surface samples`, for the
  three bounds on a finish's work.
- **A surface that leaves nothing after all** (every stretch of every
  pass under a floor or in kept material) is `surface_no_depth` and an
  empty toolpath, as a floor at the models' top is.

### dc-sim, dc-job, dc-app

```rust
// dc_sim::design
impl Design {
    /// Lowers the design to `heights` where they are below it (Surface Finish).
    pub fn lower_to(&mut self, heights: &HeightGrid, lift_mm: f64, within: &[Region], op: u16);
    /// Material that must stay: a cell's height, by its model. Never lowered.
    pub fn keep(&mut self, heights: &HeightGrid, owner: u16);
    /// Shapes kept at a height: a surface operation's keep-out shapes, owner `KEPT_SHAPE`.
    pub fn keep_regions(&mut self, regions: &[Region], z_mm: f64, owner: u16);
    pub fn kept(&self) -> &[f64];                         // NaN: nothing is asked to stay
}
pub const GOUGE_MM: f64 = 0.1;
pub const GOUGE_RANGE_MM: (f64, f64) = (0.02, 2.0);
pub const GOUGE_FLAG: u8 = 2;
pub struct Comparison { pub flags: Vec<u8>, pub places: Vec<Place>, pub gouges: Vec<Place> }
pub fn compare(field: &Heightfield, design: &Design, uncut_mm: f64, gouge_mm: f64) -> Comparison;

// dc_job::model
pub struct Placed { pub models: Vec<Model>, pub definitions: Vec<FeatureDefinition>, pub instances: Vec<FeatureInstance>, pub group: Option<Group> }
pub struct SourceStamp { pub bytes: u64, pub fnv1a_64: u64 }           // SourceStamp::of(bytes), .hex()
pub struct SourceFile { pub path: String, pub stamp: SourceStamp }     // path: source_path(project_file, model_file)
pub struct MeshChoice { pub name: String, pub units: Option<MeshUnits>, pub up: UpAxis, pub flipped: bool }
pub struct HeightmapChoice { pub name: String, pub width_mm: f64, pub height_mm: Option<f64>,
                             pub white_at_mm: f64, pub black_at_mm: f64, pub gamma: f64, pub smoothing_px: f64 }
// Amended 2026-12-09 (the maintainer's decision): `top_mm, depth_mm, inverted` replace `white_at_mm, black_at_mm`.
pub fn place_mesh(project: &Project, file: &MeshFile, choice: &MeshChoice, source: Option<&SourceFile>) -> Result<Placed, JobError>;
pub fn place_heightmap(project: &Project, file: &HeightsFile, choice: &HeightmapChoice, source: Option<&SourceFile>) -> Result<Placed, JobError>;
pub fn add(project: &Project, placed: &Placed) -> Result<Project, JobError>;
pub enum ModelEdit { Rename { .. }, Size { instance, axis, size_mm, lock }, Top { instance, top_mm }, Units(..), Up(..), Flipped(..),
                     Turn { x_deg, y_deg }, Footprint { width_mm, height_mm }, Depths { instance, white_at_mm, black_at_mm },
                     Invert, Gamma(..), Smoothing { smoothing_px } }
// Amended 2026-12-09: `Depth { instance, depth_mm }` (the top stays) replaces `Depths`; `depth()` replaces `depths()`.
pub fn edit(project: &Project, id: &ModelId, change: &ModelEdit) -> Result<Project, JobError>;
pub fn keep_tops(project: &Project, thickness_before_mm: Option<f64>) -> Project;          // SetStock
pub fn placement(project: &Project, instance: &InstanceId) -> Result<Placement, JobError>; // size, scale, Top, Bottom
pub fn world_mesh(project: &Project, instance: &InstanceId) -> Result<Option<TriMesh>, JobError>;
pub enum Reread { Mesh(MeshFile), Heights(HeightsFile) }
pub struct ModelChange { pub id: ModelId, pub name: String, pub key_before: u64, pub shape: ModelShape, pub outline: Vec<Polyline>,
                         pub instances: Vec<InstanceHeights>, pub z_mm: (f64, f64), pub outline_changed: bool }   // .line()
pub struct Update { pub path: String, pub stamp: SourceStamp, pub changes: Vec<ModelChange>, pub same: Vec<ModelId>,
                    pub added: Vec<AddedBody>, pub gone: Vec<ModelId> }
pub fn update(project: &Project, path: &str, file: &Reread, stamp: SourceStamp) -> Result<Update, JobError>;
pub fn apply_update(project: &Project, update: &Update) -> Result<Project, JobError>;   // UpdateModels, `model update`
pub fn place_added(project: &Project, update: &Update) -> Result<Placed, JobError>;     // the new bodies, when asked for
pub struct TopView { pub plan: Rect, pub shade: Grayscale, pub heights: Option<Grayscale> }   // heights: 0 none, 1 low to 255 high
pub fn top_view(model: &Model, longest_px: u32) -> Result<TopView, JobError>;         // the 2D Viewport's picture
pub fn world_heights(project: &Project, instance: &InstanceId, area: Rect, cell_mm: f64) -> Result<HeightGrid, JobError>;
pub enum SourceState { Same, Changed(SourceStamp), Missing, Unreadable(String), NotFollowed(NotFollowed) }
pub enum NotFollowed { Network, Device, Outside }                                        // .reason()
pub enum Located { File(PathBuf), NoFolder, NotFollowed(NotFollowed) }
pub struct FileStat { pub bytes: u64, pub modified: Option<SystemTime> }
pub enum Recorded<'a> { InsideProject(Vec<&'a str>), LocalAbsolute(PathBuf), NotFollowed(NotFollowed) }
pub fn classify(recorded: &str) -> Recorded<'_>;                                         // from the text alone
pub fn locate(project_dir: Option<&Path>, recorded: &str) -> Located;                    // the only maker of a path
pub fn relinked(model: &Model, path: String, file: SourceStamp) -> ModelSource;
pub fn relink(project: &Project, id: &ModelId, source: Option<&ModelSource>) -> Result<Project, JobError>;
pub fn source_lines(project: &Project, states: &[(ModelId, SourceState)]) -> Vec<String>;  // `check`, `export`, the Export step

// dc_app
pub enum Command { /* … */ AddModels(Placed), SetModel { id: ModelId, edit: ModelEdit },
                   UpdateModels(Update), RelinkModel { id: ModelId, source: Option<ModelSource> } }
// dc_app::links (re-exports dc_job::model::{SourceState, FileStat})
pub struct Links { /* per recorded path: the last stat seen, what the file held, the ignored stamp */ }
impl Links {
    pub fn to_probe(&self, project: &Project, project_dir: Option<&Path>) -> Vec<(String, PathBuf)>;
    pub fn seen(&mut self, path: &str, stat: Option<FileStat>, read: impl FnOnce() -> Result<SourceStamp, String>);
    pub fn state(&self, project: &Project, id: &ModelId) -> SourceState;
    pub fn offered(&self, project: &Project, id: &ModelId) -> Option<SourceStamp>;   // changed and not ignored
    pub fn ignore(&mut self, project: &Project, id: &ModelId);
    pub fn to_follow(&self, project: &Project, exporting: bool) -> Vec<ModelId>;     // changed, `follow` on, no export under way
}
// App::links(), App::links_mut(), App::source_lines(): the Export step's S27 lines
```

`SimPrefs` gains `gouges_mm` and `layers.model`. `Prefs` gains nothing
else: a link's state is never saved.

As built in slice 6 (`dc_job::model`, `dc_app::command::models`,
`dreamcarve model`):

- **The name is in the choice, and the source is a path with its
  stamp.** `place_mesh` and `place_heightmap` take no `name`: a
  `MeshChoice` and a `HeightmapChoice` carry it, since a file of
  several bodies names its group by it. `source` is a `SourceFile`,
  because a `ModelSource` needs the path as well as the stamp;
  `source_path` makes the path from two absolute paths without touching
  a disk, and `dreamcarve_shell::model_source::read` makes them
  absolute, reads the file and stamps it. `place_heightmap` takes the
  whole `HeightsFile`, for its `value_range`.
- **Placing measures from the stock top.** A project whose stock has
  no thickness yet takes its top at its bottom, 0, so a model is added
  before the thickness as a drawing is, and a Top or a White at is
  measured from there; `keep_tops` lifts every model with the top when
  the thickness is set, so each keeps its Top (amended after the
  maintainer's report on phase 7, which found the refusal,
  `JobError::ModelNeedsThickness`, forced the thickness before the
  model). Generation still waits on `stock_thickness_unset`.
  `project_from::mesh` and
  `project_from::heightmap` (`init` on a model, *New from model…*)
  take the thickness from the model: the height its bodies reach
  together, or the deeper of White at and Black at, rounded up to
  0.01 mm. They write no tool and no operation.
- **Bodies keep their heights relative to each other.**
  `Model::local_mesh` rests every body at 0, so the instance carries
  the difference: the highest body's top is at the stock top and a body
  whose top is lower in the file is as much lower in the stock.
- **Ids are the placement's.** `Placed` holds the next free ids of the
  project it was placed for, and `add` refuses it
  (`JobError::ModelIdTaken`) once the project has taken one, so a
  command applied to another snapshot never overwrites.
- **`ModelEdit` is one change, and its size is on an instance.** Size
  scales the plan about the middle of the model's own box and the
  height from its top; with `SizeLock::Unlocked`, Z is set alone, and X
  or Y scales the plan (never stretched) and leaves Z. Standing a mesh
  another way (units, Up, the flip, a turn) makes the outline again on
  every definition that names the model, and each instance keeps its
  transform, its top and its Z scale. White at and Black at are an
  instance's two heights, but which is the higher is the model's
  `white_is_high`: setting them on one linked copy turns the others
  over with it. `Command::SetModel` refuses a size, a Top or depths on
  a locked instance, and a change that changes nothing.
- **A flat mesh is refused** (`JobError::ModelFlat`): validation has an
  instance's top above its bottom.
- **`dc_import::model::{encode_heights, stored_heights}`** write the
  16-bit grayscale PNG a heightmap stores, beside the bitmap's
  encoder. `MeshUnits` is `dc-project`'s alone; `dc_import::model`
  re-exports it.
- **`top_view` and `source_lines` are not built**: the first is slice
  7's (the 2D picture), the second slice 13's. `world_mesh`, the mesh of
  one instance where the project puts it, is, for the ported transform
  test; slice 8's `Surface::of` builds its own in `dc-cam`, which
  `dc-job` sits above.
- **As built in slice 13** (`dc_job::model::{update, source}`,
  `dc_app::links`, `dreamcarve model update | relink`):
  `SourceState` and `FileStat` are `dc-job`'s, since `source_lines`
  and `dreamcarve-shell` read them and both sit below `dc-app`.
  An `Update` is worked out for one project and holds everything it
  changes, as a `Placed` does; `apply_update` refuses it
  (`JobError::ModelChangedSince`) once a model it names has been stood,
  placed, copied or relinked since. Its heights come from the function
  a turn uses (`restand`), so the two cannot come to differ. `same`
  lists the models whose body is what it was: only their fingerprint
  is brought up to date. A model whose body is `gone` keeps its old
  fingerprint and so stays reported as changed. `added` carries each
  new body with its index, and `place_added` is the separate step that
  makes models of them. `ModelEdit::Follow` is capability 139's switch,
  so it is a `SetModel`. `Links` is keyed by the recorded path, not by
  the model: bodies of one file share one stat and one read, and a
  model's state is the file's fingerprint against what the model
  records *now*, so an update, its undo and a relink need nothing told
  to the links. *Ignore* hides the offer (`offered`); the S27 warning
  stays. `generation::digest` hashes `Model::key` for each target that
  places a model.
- **`init` reads a PNG or a JPEG as a model only when `--white-at` or
  `--black-at` is given** (amended 2026-12-09: `--depth`; the two old
  flags are refused, naming `--top`, `--depth` and `--invert`); without them it is the picture a Photo
  V-Carve carves, as before. A TIFF and a mesh are always a model.
- **As built in slice 7** (`dc_sim::design`, `dc_job::model::view`,
  `dc_app::{import, models, scene}`, the window):
  - **`Design::keep` holds a height to the board**, from its bottom to
    its top: what a model has above the stock is air. Where two models
    overlap the higher stays, with its owner (`kept_by`), the model's
    place in `Project::models`. **`kept()` is empty until something is
    kept**, so a project with no model allocates nothing and its design
    is what it was before models; once a model is kept it is a height a
    cell, NaN off every model. `Design` compares NaN as equal to itself.
    `Heightfield::standing` makes a stock of given heights, which is
    how the sheet's preview of a heightmap is drawn by the renderer
    that draws a cut stock (and, until 2026-12-06, the Model layer and
    a mesh's preview: "Seeing a model").
  - **`top_view` returns a `TopView`**, not a bare picture: the
    rectangle of definition space it covers, the shade, and for a mesh
    a second picture of heights (0 where the model has no surface, 1 to
    255 from its lowest to its highest). The renderer needs the heights
    to tint by, and to know where the model ends. The shade is made
    from a `HeightGrid`'s slope with upstream's weights, not painted a
    triangle at a time, and upstream's light is turned for Y-up: it
    comes from the lesser X and the **greater** Y. A pixel with no
    surface beside one that has takes its neighbour's shade, so the
    edge is not blended with black. A heightmap's picture is its
    brightness as the model reads it (smoothed and curved), white where
    the file is white whichever end is high.
  - **`world_heights`** is a placed model on a grid of the board: a
    mesh's `HeightGrid::of_mesh` of `world_mesh`, a heightmap's height
    at each cell's middle. `dc_job::simulate::design` keeps it for
    every visible instance of a model. **`local_box` and
    `placement_with`** split `placement`, so that the app reads a mesh
    once for a model (`Scene`, by `Model::key`) and not once a frame.
    **`standing`** is `top_view` with the size and the overhangs,
    **`is_open`** finds a skin with holes, **`check_heightmap`** and
    `project_from::heightmap_thickness_mm` are what placing a heightmap
    checks without storing its picture: what the sheet asks every
    frame.
  - **`ModelImport` stands a mesh all six ways when it reads the
    file**, on the import thread, so a choice of Up or the flip is a
    look-up. Its button is disabled by cheap checks alone; the model is
    placed when the button is pressed, since a `Placed` is for one
    snapshot.
  - **A shape's command on a model is refused in `Command::apply`**
    (`SetOutline`, `ConvertToPath`, `ReplaceShapes`) with
    `CommandError::ModelShape`, which carries validation's
    `model_in_shape_command`; `App::arm_refusal` and
    `edit::model_refusal` are the reason the window shows on each
    disabled command.
  - **`sim_blocked` is `NoOperations` only when the project shows no
    model either.** A project with a model and no enabled operation is
    simulated with no runs, and its design is built alone.

## Algorithms

Conventions for all: project space, Y-up, Z-up, millimetres, Z = 0 at
the stock's bottom (ADR-0001). Counter-clockwise is counter-clockwise
seen from +Z. Angles are counter-clockwise from +X.

### Reading a mesh

- **STL.** Binary when `84 + 50·n` equals the length for the count at
  byte 80, else ASCII (`facet`/`vertex` tokens; a file starting `solid`
  can be binary). Normals are ignored. Vertices are welded by exact
  `f32` bits to build the index, a negative zero counting as zero. A
  file is text only when it starts with `solid` and has `facet` in its
  first 64 KiB; any other whose length does not fit its count is
  refused as cut short, where SolidCraft reads the triangles that are
  there. A text file must close each `facet` and `solid`, and a facet
  has exactly three vertices of three finite numbers, where SolidCraft
  drops the facet.
- **OBJ.** As the table says. Numbers are read strictly (`1.5mm` is
  refused, where upstream's `parseFloat` reads 1.5), and a face of
  fewer than three corners is counted with the faces skipped.
- **3MF.** The package is a zip (`zip`, already in the tree); the model
  part is the target of the root relationship of type
  `…/3dmanufacturing/2013/01/3dmodel`, read with `roxmltree` (in the
  tree under `usvg`; listed directly). Read: `model@unit` (micron,
  millimeter, centimeter, inch, foot, meter), `resources/object` of
  type `model` with a `mesh` (`vertices/vertex@x,y,z`,
  `triangles/triangle@v1,v2,v3`) or `components`, and `build/item` with
  its `transform` (twelve numbers, row-major 4 × 3 as the specification
  writes it). One body a build item, components flattened. Any other
  namespace on the model element is a note naming it, and the core mesh
  is still read; a `requiredextensions` prefix of any namespace but the
  core's refuses the file (`MeshExtensionRequired`, each extension by
  its name, namespace and prefix), and one the model never declares
  refuses it as invalid (`MeshRequiredPrefixUndeclared`). Zip limits: 512 MB
  unpacked, one model part. Ported from SolidCraft's reader and checked
  against the published core specification (ISO/IEC 25422); both are
  cited in the module's header. As built: a package with no StartPart
  relationship is refused (SolidCraft falls back to
  `3D/3dmodel.model`); elements are matched in the core namespace; only
  objects of type `model` are cut, and a build item that places none is
  left out with a note; base materials are a note; a build item that
  cannot be placed (a missing object, a loop, components more than 16
  deep) refuses the file; a body beyond `MAX_COORDINATE_MM` is refused;
  the package may have 10 000 entries; the model part may unpack to
  192 MB (96 bytes a triangle of the limit), checked from its entry's
  stated size before it is inflated, since its tree costs several times
  that, and may be nine million XML nodes; XML nested more than 128
  deep or an element of more than 96 attributes is refused before
  `roxmltree`, which recurses without a bound and compares an element's
  attributes pairwise, parses it; a model may declare 64 namespaces
  beyond the core's and require 64 prefixes; the triangle limit is on
  the file's triangles as defined and again as placed. A file whose
  required extension the reader does not support is refused, as the
  specification has a consumer do (3.4; the maintainer's decision of
  2026-12-02, which replaced a note): the reader supports the core
  alone, and reads nothing of the Production, Beam Lattice, Slice or
  Materials extensions.
- Refusals name the line for ASCII STL and OBJ and the element for 3MF.
  More than `MAX_TRIANGLES` triangles is refused with advice to reduce
  the mesh.

`Model::local_mesh` applies, in order: units (× 25.4 for inches); Up
(`Z`: nothing; `Y`: `(x, y, z) → (x, −z, y)`; `X`: `(x, y, z) → (−z, y,
x)`; both are rotations, so nothing is mirrored and no winding changes);
flipped (a half turn about X: `(x, −y, −z)`); the turns about the box's
centre, X then Y; then Z shifted so the lowest point is 0. X and Y are
not shifted.

### Reading a picture

`read_heights` gives every format's samples as one `Gray16`, which
`dc_job::model` stores as a 16-bit grayscale PNG.

- **PNG:** 8- and 16-bit gray as they are (8-bit × 257). Colour and
  palette by Rec. 601 luminance at 16 bits with
  `ImportWarning::ImageColourConverted`; alpha laid on white first, as
  a bitmap's is, with `ImageAlphaFlattened`. This is a 16-bit path
  beside `dc_import::bitmap`, which keeps the high byte only.
- **JPEG:** `zune-jpeg`, as `bitmap` reads it, × 257.
- **TIFF** (`tiff`, decode only; strips and tiles; uncompressed, LZW,
  Deflate and PackBits): the first image of the file. 8- and 16-bit
  unsigned gray as PNG's; RGB by luminance. **32-bit float gray** (and
  16- and 32-bit signed, which the same data comes in): `lo` and `hi`
  are the least and greatest finite samples that are not the no-data
  value; a sample becomes `round((v − lo) / (hi − lo) × 65535)`. The
  no-data value is the number in the GDAL no-data tag (42113) when the
  file has one; no-data and non-finite samples become 0, counted in
  `ImportWarning::HeightsNoData { cells }`. `value_range` is `(lo, hi)`.
  `hi == lo` is `ImportError::HeightsFlat`. Georeferencing tags are
  ignored: the footprint is the user's width. Any other sample layout
  is refused by name. As built: the no-data value applies to the float
  and signed layouts alone; an 8- or 16-bit gray that says white is
  zero is turned, and a float or signed one that says so is refused;
  RGB is 8 or 16 bits a channel, its samples together.
- Limits: `MAX_BITMAP_SIDE_PX` (8192) a side, as a bitmap's, checked
  from the header before any pixel is decoded. A TIFF's first directory
  is walked by the reader itself for that, before the `tiff` crate sees
  the file, and an entry the decoder reads that claims over 1,048,576
  values is refused there; the decoder then holds at most 256 MiB in a
  buffer (8192² samples of 32 bits), which refuses 16-bit RGB over
  about 44 megapixels.

65 536 levels over a relief 50 mm deep are 0.0008 mm apart, so
quantising float data loses nothing that can be cut.

### The outline

The mesh's triangles projected to XY, zero-area ones dropped, wound
counter-clockwise and unioned by `dc_geometry::union` in batches of
20 000; holes filled; paths under 1e-5 of the largest area dropped;
simplified to 0.01 mm. A heightmap's is its rectangle. For a mesh over
200 000 triangles the outline is `HeightGrid::of_mesh(…).mask()` at
1/2048 of the longer side, grown by half a cell.

As built: the tolerance is the caller's (`OUTLINE_TOLERANCE_MM` is the
0.01). Before the simplification, vertices on a straight line between
their neighbours (within 10⁻⁶ mm) are dropped: a union leaves one where
a triangle's edge inside the outline ends on it, which ones depends on
the batches, and Douglas-Peucker would keep some. The grown outlines
of a large mesh are unioned, since two a cell apart then meet; its
outline keeps the cells' steps, some thousands of vertices.

### Sampling: the height grid

`HeightGrid::of_mesh` visits each triangle's cells conservatively (every
cell its XY triangle reaches into, row by row) and gives a cell the
highest the triangle reaches over it: the triangle is clipped to the
row and then to the cell, and a flat face is highest at a corner of
what is cut from it. Upstream samples the plane at the cell's centre
and so can sit half a cell's rise too low on a slope and miss a
triangle smaller than a cell [C]. A grid here is never below the model,
and above it by no more than the model rises across a cell.

Clipping takes no division by the triangle's area, so a wall is its own
top edge and needs no rule. (The first draft of this section took the
triangle's plane at the cell's highest corner, capped at the triangle's
highest vertex: an upper bound on the same number, loose in the cells a
triangle only partly covers, and unsound in rounding for a face near
vertical.) A triangle is over a cell when it reaches more than a
billionth of a cell into it, so a wall standing exactly on a line
between cells does not make the cells beyond it as high; the closed
rectangles of the cells on its high side still hold every point of it,
which is what the drop reads.

A heightmap fills the grid with `from_fn`: the highest its blended
surface reaches anywhere over the cell, exactly, as a mesh's cell is
(`dc_cam::surface::heights`, slice 8). The first draft took the blend at
the cell's four corners, its centre and every pixel centre inside it,
which is below the surface where a ridge crosses a cell between its
corners. Between four pixel middles the blend is linear along each of
the picture's axes, so it has no peak of its own and its highest over
any piece of the plane is on the piece's edge: a pixel middle inside
the cell, or a point of the cell's own edge, where the blend is a
quadratic of the distance along and three values give its peak. The
cell is carried into the picture by the inverse of the instance's
transform, so a turned, scaled or mirrored heightmap is read as exactly
as an upright one. A cell that reaches less than 10⁻¹⁰ of its size onto
the footprint has no height.

The surface a strategy sees is `max(model, floor)` clamped to the stock
top: cells with no surface inside the area take `Surface::floor_at`,
and nothing is above `thickness`. So a model standing above the stock
cuts as far as the stock goes, and a tool beside the model comes down
to the floor and no lower.

**Cell size.** Asked: `min(R / 8, spacing / 4)`, never under 0.02 mm,
with `R` the tool's radius and `spacing` the pass spacing (for constant
scallop `min(R / 8, spacing / 2)`). Limit `MAX_SURFACE_CELLS =
4 000 000`: over it the cell is `× √(cells / limit)` and
`surface_sampling_reduced` is raised. Upstream asks `R / 3` and limits
to a million; the finer grid is what holds the bench tolerance once
sampling is conservative, because the cutter then rides at most one
cell's rise above the true surface and never below it. Constant scallop
refuses a cell coarser than its spacing, as upstream does.

**Fine cells, for a finish** (`dc_cam::surface::refined`,
`Surface::refined`). The cell above is too coarse to hold a cut to the
bench's 0.3 mm: a cutter rides up to its diagonal of rise above where it
could be and stands that far off a wall, 0.56 mm for a 6.35 mm tool
(measured on the exact shapes: up to 0.49 mm along the surface's
normal). A grid fine enough everywhere would be tens of millions of
cells for a large part. So a finish drops its cutter on **fine cells of
at most 0.04 mm** (`FINE_CELL_MM`) that are made only where a cutter
comes near touching:

- The area is laid out in square tiles of 64 × 64 fine cells, a whole
  number of the grid's cells across (so a fine cell is 0.037 to 0.04 mm
  for any cell from 0.04 to 2.56 mm). A tile's cells are made the first
  time a drop may touch something in it, exactly as the grid's cells
  are: the highest the models reach over the cell, the floor, the stock
  top. A mesh's triangles are listed by tile once, so a tile reads only
  the triangles that reach it; a triangle that reaches more than 64
  tiles is listed once for all (fewer, if the list would pass 16
  million entries).
- Over a tile's cells are six more levels, each cell the highest of the
  four under it, and over the tiles the highest of the grid's own cells
  on and round each. A drop goes down from the tiles, highest first,
  and leaves out whatever cannot be higher than what it has found. What
  it finds is the highest of all the fine cells, whichever were made
  first: the tiles held are a cache.
- At most 2 048 tiles are held (90 MB), the half least lately read let
  go when a new one is needed: a pass reads the tiles along its line.

This holds at any size of part, since the fine cells do not depend on
`MAX_SURFACE_CELLS`: the grid's own cell only decides how large a tile
is. The grid's cell is still what the passes' samples, the depth limit
and a link's test are stepped by, and what a rough reads.

Grids are cached per generation in a small map keyed by the surface's
key, the area and the cell, inside the call; nothing is global. (Not
built in slice 8: see "Data model → dc-cam".)

As built: the area every grid of a surface covers is the box round the
domain grown by `R`, so that whatever is under a cutter anywhere in the
domain is in the grid. A floor is the highest `floor_at` reaches
anywhere over the cell (a tab's top where a tab's footprint comes
within the cell), so every cell of `Surface::grid` has a height and
`drop_tip_mm` on it answers everywhere in the domain. Over the limit the
cell is made a thousandth larger at a time after the square-root step,
until the count, rounded up to whole cells each way, is within it.

### The drop

`drop_tip_mm(grid, tip, p)`: over the cells within `R + cell` of `p`,
with `d` the distance from `p` to the cell's nearest point,
`max(z_cell − tip.height_mm(d))` over cells with `d ≤ R`. `height_mm`:
flat 0; ball `R − √(R² − d²)`; V and tapered ball nose
`BitProfile::height_mm`. Every cutter is a cylinder above its profile,
which the `d ≤ R` test is. Cutter-location Z is the drop plus the stock
to leave.

What the drop holds, proved in `surface/drop.rs` and tested against the
exact shapes for all four cutters (slice 8). Write `T*` for the contact
height, the least tip height at which no point of the cutter is below
the model.

- **Never below:** `drop_tip_mm ≥ T*`. Every point within `R` of `p` is
  in the closed rectangle of a cell at least as high as the model
  there, whose nearest point is no farther from `p`; `height_mm` never
  falls going outward. Each cell is taken two billionths of a cell
  nearer than it measures, which covers the grid's own rule that a
  triangle is over a cell only when it reaches a billionth of a cell
  into it.
- **Not far above:** `drop_tip_mm` is at most the contact height of the
  same cutter made a cell's diagonal, `√2 · cell`, wider in plan. Over
  a surface of slope `m` that is `m · √2 · cell` above `T*`: one cell's
  rise across its diagonal. Beside a wall the cutter stands off by up
  to a cell's diagonal more than it must.

A finish asks more (`Refined::drop_over_mm`, "Sampling → Fine cells"):
the drop **along a straight stretch** `ab` of the plan, the highest tip
height at which the cutter, its axis anywhere on the stretch, has no
point under the surface: `max(z_cell − height_mm(d))` over the fine
cells, `d` the distance from the stretch to the cell. A cell is weighed
as the disc about its middle through its corners, which is what makes
the levels over it sound (a cell's disc holds the discs of the four
under it) and needs no rule for a pass at an angle. Its two bounds, with
`f` the fine cell, proved in `surface/refined.rs` and tested on the
dome, the cone and the wedge with the four cutters:

- **Never below** the contact height of the cutter anywhere on the
  stretch.
- **Not far above:** at most the contact height of the same cutter
  made `√2 · f` wider in plan, 0.057 mm at most: `m · √2 · f` over a
  slope `m`, and that far off a wall.

`drop_tip_mm` on the grid stays what a rough, the depth limit and the
tests of the grid itself read.

### Sections

`Surface::section(z, tol)` answers "where is the model at or above
this level", as regions.

- **Mesh:** `slice` just above `z` (`ε = max(height × 1e-6, 1e-6)`),
  closed chains decimated to `tol` with the deviation measured, even-odd
  union. No closed chain but open ones: the outline, and
  `surface_open_mesh`.
- **Heightmap:** `HeightGrid::contours(z)` of its grid at the
  operation's cell, decimated the same way. As built, the contour is
  taken the same hair above `z` as a mesh is sliced, so that a flat of
  the model exactly at a level is in neither's section: a cutter at
  that level touches the flat and does not cut it.

Strategies only ever use sections cumulatively from the top down, so an
overhang's shadow is kept and both producers describe the same thing: a
mesh's cumulative section is where its top surface is at or above `z`,
which is what the grid's contour is.

Budgets, per level, counted after decimation: 50 000 vertices for
rough and cleanup, 12 000 for waterline (raised to 50 000 on
2026-12-11, below). Over budget a mesh is
`CamError::SurfaceTooDense`, as upstream. A heightmap instead takes its
contour from a grid of twice the cell, and twice again, with
`surface_sampling_reduced`: functional 149 promises a large picture
cuts.

As built in slice 8:

- **The budget counts the section's own corners**, the meshes' rings
  after decimation and the heightmaps' with them. What else a level
  costs a strategy (what it has protected above, the neighbours) is
  the strategy's to count: upstream counts those in one sum in its
  rough.
- **A coarser grid is made from the finer**, each cell the highest of
  the four it covers, so nothing of the model is given up; it is made
  at most six times (64 times the cell), after which the level is
  refused like a mesh's.
- **Several targets:** each mesh's rings are filled even-odd on their
  own, then the targets' areas are united; a mesh with open chains and
  no closed ring at the level stands in by its own outline alone.
- **The slicer differs from upstream in three things**: a triangle with
  a corner exactly on the level and its other two either side gives its
  piece (upstream takes that corner twice and loses it, which opens the
  ring); nothing is cached; and over 2 000 open chains nothing is
  stitched, since the stitching costs the cube of their number. Open
  chains are counted either way and never closed.
- **Decimation is upstream's `simplifyClosedRing`** (two runs of
  Douglas-Peucker from the first point and the point farthest from it),
  not `dc_geometry::simplify`, because a reader must have the deviation
  it cost: the thinned ring grown by it holds the ring.
- **A dense contour heightmap and the Waterline's limit (2026-12-11).**
  A Waterline on the maintainer's layered map was refused at Z 9: its
  outline there had 18 248 corners, most of them chords of the
  drawing's fitted curves a few hundredths of a millimetre long, and a
  contour heightmap's section was never thinned. The budget is now two
  numbers (`SectionBudget`): up to `exact` a level is as before, a
  contour heightmap's section its regions exactly; over it each contour
  target's outlines are thinned within the reader's tolerance as a
  mesh's slice is (the Waterline's 0.005 mm, which its rings' stand-off
  already allows for, and the section's deviation says it), and a
  picture's grid coarsened; over `most` after that the level is
  refused. The rough's are both 50 000, as before; the Waterline's are
  12 000 and 50 000, so no Waterline that was cut moves. The limit
  guards work, not correctness: measured on generated traced shores in
  one 120 × 90 mm map, a Waterline took 1.8 s and 113 MB at 2 300
  corners a level, 3.1 s and 117 MB at 34 000, 5.7 s and 357 MB at
  68 000 and 22 s and 869 MB at 134 000, nearly all of it offsetting
  the levels, whose crossings grow faster than the corners; a larger
  map costs more by its area, as a rough does. The refusal names what
  to do for the kind of model with the most of the corners
  (`DenseModel`): reduce a mesh, smooth a picture or use fewer pixels,
  simplify a drawing's curves or carve a smaller part with *Inside
  shapes*.

### The boundary, the floor and kept material

`Surface::of_*` works these out from the project, never from another
operation's toolpath.

- **Targets.** Each target instance's model in world space:
  `local_mesh` mapped by the instance's transform in plan and by `z =
  z_bottom + local_z × (z_top − z_bottom) / h`. A mirrored transform
  reverses winding (`TriMesh::map`). Several targets are one surface.
- **Domain** (where the tool's centre may cut):
  - *To the model's edge* (the default, 2026-12-06) and *Around the
    model, down to its base*: the targets' outlines, grown by `R` for a
    finish and by `2·(R + leave) + 0.001` for a rough (upstream's
    one-ring envelope [H]). A finish thus reaches a tool's diameter past
    the outline and a rough clears the ring a finish of no larger tool
    needs.
  - *The whole stock*: the stock's rectangle, grown by `R` for a rough.
  - *Inside shapes*: the `within` shapes' regions, inset by `R` (the
    cutter stays inside them), less the `keep_out` shapes grown by `R +
    leave`.
  - Less, always: other models' outlines grown by `R + leave`, and for
    a finish the slope domain.
- **Floor.** `max(0, lowest target z_bottom, pocket floor)`, plus the
  axial leave for a rough. The pocket floor is `thickness − depth` of
  the deepest enabled Pocket whose region contains every target's
  outline; a Pocket that contains only part of one does not count.
  Under a point, `floor_at` also rises to a tab's top inside a placed
  tab's footprint grown by `R`, for tabs of a Profile that names a
  target [D, tabs]. A floor at or above the model's top is
  `surface_no_depth`.
- **Beside a heightmap** (the maintainer's decision of 2026-12-02) the
  surface continues flat at the picture's edge height: a point outside
  the rectangle takes the height of its nearest point of the
  rectangle's border (`HeightSamples::nearest`, `at_nearest`, the one
  function every reader uses), a corner's pixel beyond a corner. Every
  reader of the surface has it: a heightmap's cell (`Picture::
  highest_over`) holds, beside the exact highest over the part on the
  footprint, the highest over the box its corners' nearest points span,
  so the strategies' grid and fine cells, and the sections a rough and
  a Waterline take (over the pictures' rectangles and all of
  `Surface::area`), see it; `floor_at` rises to it off the rectangle;
  the safety pass makes the same `Surface` and holds a program to it;
  and the simulation keeps it (`world_surface`,
  `Design::keep_unless_asked_lower`) where a Surface Finish of the
  heightmap reaches, its domain and its cutter's radius, except where
  another operation asks a cell lower on purpose, so a cut-out through
  the margin is not a gouge; farther out the margin is stock. The grid's cells are clamped to the stock top as before, so
  the margin is never material above it. A heightmap whose rectangle
  is partly off the stock continues the same way; nothing is cut off
  the stock, which every operation keeps to. A mesh's outline is where
  its material ends: beside it the floor is as before, but for the
  boundary below.
- **To the model's edge** (the maintainer's decision of 2026-12-06,
  after a rough *Around the model* cut a part as thick as its stock
  free all round: "3D roughing should not cut the perimeter, the
  profile should do that"). Outside the targets' united outline the
  surface continues at the meshes' **rim**: a point takes the height
  the meshes have, seen from above, at the nearest point of the
  outline. It is the heightmap's rule, for meshes, and is built the
  same way, once (`surface/rim.rs`): the outline is cut into stretches
  of 0.25 mm or less, each holding the highest the meshes reach over
  it within 0.002 mm in plan (looked for four times wider, and again,
  up to 2.5 mm, where a simplified or gridded outline stands off the
  mesh; a stretch no mesh is near, a heightmap's, holds nothing and
  that heightmap's own rule continues there). `Rim::at(p)` is the
  nearest stretch's height outside the outline; `Rim::highest_over(cell)`
  the highest of every stretch within `d(c) + 2h` of the cell's middle
  `c`, `h` its half diagonal, which holds the nearest stretch of every
  point of the cell, so a cell is never below the rule at any point of
  it and a fine cell never above the coarse one over it. Every reader
  has it from `Surface`: the strategies' grid and fine cells
  (`models_from`), the grid the sections are contoured from
  (`Surface::sections`, so a rough's levels, `surface_rough_areas`, a
  Waterline's rings and a cleanup's terraces keep above it),
  `Surface::floor_at` and `continued_at`; the safety pass makes the
  same `Surface`; the simulation asks `surface.grid` in the finish's
  domain and keeps `continued_at` where a finish *To the model's edge*
  reaches, unless another operation asks a cell lower
  (`keep_unless_asked_lower`), so the Profile that cuts the part out is
  not a gouge. The plan is *Around the model*'s exactly: the cutter
  still travels the margin, and never goes below the rim there. Upright
  sides: the rim is the top, nothing is cut round the model, and a
  rough of a model as thick as its stock has no level its tool fits
  at unless the model has a hollow wide enough (`surface_no_room`, a
  warning). A rounded edge: the rim is the widest line. A
  model widest at its foot (a cone, a drafted wall) has its rim at its
  bottom and is cut round to there, as *Around the model* cuts it. The
  rim is read from the faces at the outline, so on a faceted round
  edge it is up to a facet's rise across 0.002 mm (and across the
  outline's 0.01 mm simplification where that cut a corner) above the
  widest line: 0.015 mm on a ball of 24 bands. `surface_finish_outside_rough`
  takes a rough *To the model's edge* as having cleared only the
  outline for a finish with another boundary, which goes on down the
  ring the rough left.
- **Kept material.** `Kept` holds the `keep_out` regions as columns
  from the bottom to the stock top, and everything outside *Inside
  shapes*' `within`. `Kept::clear_at(tip: Point3)` is upstream's exact
  test (`profileZ`, with the tapered ball nose added): with `d` the
  distance in plan from the tip's axis to the nearest kept edge (0
  inside a column), the tip is clear when `d ≥ R` or `tip.z ≥ top −
  tip.height_mm(d)`, `top` being the column's;
  `segment_is_clear` samples at `R / 32`; `split_polyline` breaks a
  pass where it fails. A pass breaks at kept material; it is never
  lifted over it.

As built in slice 8:

- **A rough takes an end mill or a ball nose**, and its `Surface` has a
  flat tip of that radius whatever the cutter: the levels are cleared
  with a flat cutter's footprint, which a ball is inside. A finish's
  tip is its tool's shape.
- **Other models** are every instance of a model that the operation
  does not name, visible or not.
- **The whole stock, for a rough**, is grown by `R` round its corners
  as every growth here is (round joins), not squared.
- **An empty domain is `CamError::SurfaceEmptyBoundary`**, raised by
  `Surface::of_*`; the slope domain (slice 15) is taken off afterwards
  and warns instead.
- **The domain's booleans work to 0.001 mm**, and **the cutter may come
  within `KEPT_CONTACT_TOLERANCE_MM` (0.002 mm) of touching kept
  material**: a pass laid along the domain's edge is a radius from the
  column by construction, give or take those chords, and without the
  tolerance would break along its whole length. Upstream's is four of
  its Clipper's units for the same reason.
- **No stock to leave in the kept test.** Upstream lifts the test by
  the axial leave because its retained material includes the plate a
  model stands on; a column here is not the model.
- **A Pocket whose own targets include the model's outline** cuts
  round the model as an island, its area does not contain the outline,
  and it does not count. A Pocket whose targets cannot be resolved is
  passed over (it fails its own generation), which leaves the floor at
  the models' bottom.
- **A tab's footprint** is the stretch of the target's outline the tab
  is on (its `width_mm` and half the Profile's tool at each end, since
  the Profile centres the tab on its own path), as wide as the
  Profile's kerf on the kerf's side: outside the outline for an Outside
  Profile, inside for an Inside one, half the tool either side for On
  line; all of it grown by the surface cutter's `R`. A tab counts once
  for each enabled Profile that names its target.
- **`surface_no_depth`** is a floor at or above the lower of the
  models' top and the stock top, since nothing above the stock is
  material either.
- **A finish *Around the model* (and *To the model's edge*) in a recess
  keeps the recess's walls** (slice 12). Where a Pocket's area contains the models, the margin
  round them is of the recess: the domain is also held the cutter's
  radius inside the area of the deepest such Pockets, and everything
  outside that area is kept material, a column to the stock top, as
  outside *Inside shapes*' `within`. Before, the cutter's centre went a
  radius past the outline whatever the walls, and its side into them.
  Where a shallower Pocket also contains the models, what it cleared
  above its own floor is taken as standing: more is kept than is
  there, never less. A rough already holds each level to the Pockets;
  *The whole stock* and *Inside shapes* are the user's own word and
  are as they were. A recess with no room for the cutter is
  `SurfaceEmptyBoundary`.
- **`Kept`** also answers `required_tip_mm(p)` (upstream's
  `requiredTipZ`) and `distance_mm(p)`, and `split_polyline` takes the
  Z a caller will write at a new point (upstream's `sampleZ`, which
  Waterline needs).

### Surface Rough

1. Levels: from `min(thickness, model top)` down by the stepdown to the
   floor, the top itself not a level, the floor always one; plus every
   flat of a mesh whose area is at least `π·(R + leave)²`, raised by the
   axial leave [H]. A heightmap has no flats.
2. For each level, top down: `protected = section(z − axial leave)` ∪
   everything protected above ∪ neighbours' cumulative sections ∪ kept
   columns ∪ tabs whose span holds `z`; `clearable = domain −
   protected`, cleaned by `−(0.001 + deviation)` then `+0.001`; regions
   inset by `R + radial leave`. An empty level is skipped
   (`surface_floor_collapsed` for a flat's).

   **Amended (slice 12, after the safety pass's finding): `protected`
   is everything the models have at or above `z − axial leave`, seen
   from above**, not only their sections at the levels. A flat cutter
   is a cylinder from its tip up: with its tip at `z` over the plan
   point `p` it is in a model exactly when some point of the model at
   or above `z` is within `R` of `p`. So the keep-out is the plan of
   the part of the model at or above the level, grown by `R + radial
   leave`, and that plan is `{p : top(p) ≥ z}`, the model's shadow
   from the level up. The sections at the levels are inside it, but a
   model wider between two levels than at either (a ball about its
   equator, a post that leans, a flange) has a part in neither
   section, and a rough that protects sections alone cuts into it: by
   `r − √(r² − (step/2)²)`, about `step² / (8 r)`, for a ball of
   radius `r` with the two levels either side of its equator.
   PureCutCNC does (`protectedAbove`); DreamCarve must not (S24).

   The rule, exactly: `protected(z_k) = protected(z_{k−1}) ∪
   section(z_k) ∪ under(z_k, z_{k−1})`, where `under` is the plan of
   every **down-looking face** of the meshes cut to the heights
   between the two levels (above the first level, everything above
   it). Nothing is left out: a point of the shadow in neither section
   has model over it between the levels and none at the lower; going
   down from there the model is left through a face that looks down,
   between the two heights, so the point is in that face's plan.
   Nothing is added that should not be: every such face is part of
   the model at or above the level. No slicing at heights between,
   and no tolerance: the faces' plans are exact, joined by the
   booleans (corners to about 10⁻⁸ mm) and not thinned.
   `dc_cam::surface::shadow` (`Undersides`, `Walk`), DreamCarve's own.

   - *A face that looks down* is one wound clockwise seen from above,
     in a part of the mesh that is closed, wound one way throughout
     (every edge shared by exactly two faces running opposite ways)
     and encloses a positive volume. Any other part (open, wound
     inconsistently, inside out, or a hollow inside a model) gives
     every face that is not a wall, which costs time and never
     safety. A face whose plan is under 10⁻¹⁴ mm² is passed over (it
     hides less than 10⁻⁶ mm); a face that only touches a level from
     below gives nothing, as a flat at a level is touched.
   - *A heightmap* is a height over every point: nothing is under
     anything, its section at a level holds every section above, and
     the rule adds nothing to the contour of its grid.
   - *A model with no face that looks down above its foot* (anything
     a three-axis machine can cut whole) has no such plan, and its
     levels are what they were: both PureCutCNC rough cases and
     acceptance 190's 66 programs are unchanged.
   - *In a recess* the ring's footprint is the sections and these
     plans together.
   - *Upstream's solid floor* (a section over 95 % of the outline is
     taken as the outline below) had hidden the flaw whenever the
     level above the widest part was within 0.2236 of the radius of
     it; it stays, and is no longer what S24 rests on. Not for a rough
     of heightmaps alone (2026-12-11): it only sealed a pit under 5 %
     of the outline below a step level above the pit's floor, which was
     then never cut.
   - *Bound*: with nothing left, no part of the cutter is inside the
     ball's own triangles along any cutting move (swept every
     0.05 mm, arcs along their curves; 0.4805 mm before), counting
     what of the model is more than 0.000025 mm above the tip, the
     height a section is taken above its level. *Cost*: one pass over
     the faces to sort them into parts, then each down-looking face
     is cut and joined once for each level it spans; nothing for a
     model without them (the block case 1.75 s before and after, the
     model-in-pocket case 0.04 s).
3. Each level's regions go to the Pocket code. `pocket::Setup::cut`
   today builds a region's rings or raster lines once and replays them
   at every pass height; slice 9 split that into
   `pocket::level::plan_level(settings, regions, shapes, anchor) →
   LevelPlan` and `cut_level(plan, Level { pass, z_mm,
   descent_from_z_mm }, rates, entry_warnings) → Vec<CutBlock>`, which
   Pocket calls in its loop and rough calls once a level, with safe Z as
   `descent_from_z_mm`, no rest references and no relief. Entry is
   `entry::plan` against the level's own regions, always from safe Z
   [H]. The level code tests no cutter: the flat-cutter test stays in
   `Setup::of`, which `generate_pocket` and V-Carve's clearing share,
   so rough accepts an end mill or a ball nose. `sequence` wants a
   shape's passes numbered from 0 without a gap, so rough numbers
   passes a shape, not a level.
4. Order: *By level* runs every region of a level before the next. *By
   area* generates each target apart and joins the blocks nearest
   first, when there are several targets.
5. Links between regions stay down only inside the level's clearable
   area eroded by `R` and within `1.5 × stepover`.

A ball nose roughs with the flat model: its tip is inside a flat
cutter's volume, so nothing is gouged, and it leaves more.

As built in slice 10 (`dc_cam::surface::rough`), where it differs from
the steps above:

- **Levels start at the stock top**, not at `min(thickness, model
  top)`: with a model whose top is under the stock top that rule left
  the stock over the model uncut, a slab the finish would meet at full
  depth. Nothing above the stock is a level (upstream starts at the
  higher of the two). A flat's level counts only faces that look up,
  and a flat at the stock top is not a level.
- **At most 10 000 levels**, the flats' with the step-downs', counted
  after they are merged: over it `CamError::SurfaceTooManyLevels`
  names the count and the limit. Nothing is left out to come under it.
- **A level's area is not `domain − protected`.** `Surface::domain` is
  where a cutter's centre may be, and the Pocket code insets what it is
  given by `R + radial leave` itself, so a level is cut from what the
  cutter's whole body may be over: the outline grown by `2·(R + leave)
  + 0.001` (and by twice what thinning has cost, as upstream), or the
  stock, or the shapes to cut within less those to keep out of; less
  the neighbours' outlines; all of it on the stock. Every point cut is
  inside the domain. With *Inside shapes* the cutter's edge is its
  radial leave inside the shapes, as it is from the models.
- **The cutter never passes the stock's edge** (the off-stock rule
  every operation is held to, at generation and by the safety pass):
  *The whole stock* puts the cutter's edge on the stock's edge, not its
  centre, and the draft's "grown by `R` for a rough" is not used. The
  corners of the stock keep what a round cutter leaves.
- **A neighbour is kept out of by its whole outline at every level**,
  as the domain has it, not by its sections level by level.
- **By area with several targets** cuts each as an operation of its
  own that keeps out of the others; the sequencer takes the nearest
  next. With one target the two orders are the same moves.
- **Links are the sequencer's**: a link stays down inside the area the
  two blocks it joins have cleared (inside the level's area eroded by
  `R`), within `1.5 × stepover`; a raster's own links between its lines
  are the Pocket code's.
- **The budget of corners** counts the protected area as it is used,
  joined (the section, what is protected above, the tabs), where
  upstream sums the parts.
- **No level the tool fits at** is `surface_no_room` and no move, a
  warning (an error, `SurfaceNoLevels`, until 2026-12-06: an operation
  with nothing to cut is no reason to stop the others' export, and a
  Pocket with no room is a warning too); it carries the tool and
  whether the boundary is *To the model's edge*, where what is too
  narrow is what is above the models inside their outline. A floor
  at or above the top is `surface_no_depth` and no move.
- **A model cut free is `surface_frees_model`** (`surface/held.rs`,
  `Surface::frees`; 2026-12-06), raised by the rough for each part
  that cut something and by each finish strategy. Round the outer
  edge of each piece of the targets' united outline, every 0.5 mm, the
  point where the cutter's centre runs beside the model (the outline
  moved out by the radius and the leave beside) is asked: off the
  stock nothing joins the model; where `domain_holds` is false the
  stock stands and holds it; else the lowest the tip may be there is
  the floor, a tab's top (`floor_within`) and the continued surface
  with what a rough leaves above (`continued_at`), and less than
  `FREE_SKIN_MM` (0.2 mm) of stock under it holds nothing. A piece is
  free when every point asked is cut through, and each target in it
  is named. The project's own measure of a through cut is exact
  (`EPS_MM`), which a rim read from a mesh's faces never is: hence the
  0.2 mm. From the `Surface` alone, never a simulation (S22). A rough takes
  no tool that records a flute length, so `surface_beyond_flute` is the
  finish's.
- **Each level is checked as a Pocket's passes are** (S9): the cutter's
  footprint along its cuts in the level's own area, its centre on every
  ramp and helix in the level's tool-centre area.
- **Under a Pocket the ring follows the model at the floor**
  (upstream's `useModelFloorEnvelope`): when an enabled Pocket's area
  contains every target's outline, the envelope is grown from the
  models' sections at the operation's levels, joined (what stands above
  the floor), not from the stored outline, and each level is held to
  the areas of the Pockets whose floor it is at or above. What of a
  model is under the floor is stock and does not widen the ring.
- **Parity** (the maintainer, 2026-12-02; open question 8) is compared
  at the toolpath until slice 12 writes a program
  (`crates/dc-cam/tests/surface_golden.rs`), on the two fixtures
  converted to millimetres, since upstream's margins and thinning
  tolerance are in project units. Round corners stay: corners are not
  compared, a corner's neighbourhood being the disc of `2.42 · g +
  0.05` mm round a turn of upstream's of over 20°, `g` its distance
  from DreamCarve's cuts. Asserted: the levels exactly; the rings along
  the model's wall within 0.01 mm outside corners, and never farther
  from the model inside one; the ring round a model in a recess within
  0.02 mm (twice the thinning tolerance). Not matched: inside the
  block's envelope the rings differ by up to 0.75 mm away from corners
  (where round rings from the model meet the rings from the wall, and
  where the ring tree's thinning moves the innermost ring), held at
  0.8 mm with the 0.01 mm comparison ignored. Each case's README has
  the figures.

### Surface Finish: Parallel

As [D], with these differences.

- Scanlines are lines of constant `v` in the frame turned by
  `−angle_deg`, from the lowest `v`, the first pass from the lowest
  `u`. The angle is DreamCarve's: `+30` here is upstream's `−30` [M11].
- Samples every `max(cell, min(spacing, R / 2))`; each takes
  `drop_tip_mm + leave`, then the floor.
- *Both ways* is upstream's order. *Conventional* and *Climb* cut every
  pass in one direction and link back at safe Z: with the passes
  stepping toward +v, a pass cut toward +u has the uncut side on its
  left, which is conventional for a clockwise spindle; Climb is toward
  −u. (Upstream ignores the direction for parallel.)
- After the chain, points within 0.001 mm of the line between their
  neighbours are dropped, so a flat is two points and not one a sample.
- A keep-down link needs: XY length at most `2 × spacing`; every
  sample of the straight link at `max(cell, R / 2)` at or above
  `drop_tip_mm + leave − cushion` with `cushion = max(cell / 2,
  0.001)`; `Kept::segment_is_clear`; inside the slope domain. Upstream
  leaves the stock to leave out of the link's test; here it is in.

As built in slice 11 (`dc_cam::surface::parallel` and `refined`), where
it differs from the bullets above or adds to them:

- **The passes are laid out over the domain, and cut only where the
  cutter is on the stock.** Pass `k` is at the domain's lowest `v` plus
  `(k + ½) · spacing`, upstream's rule. The cutter's centre is kept its
  radius inside the stock's edges, the off-stock rule every operation
  is held to, by cutting each pass's stretches short there: a pass the
  cutter is nowhere on the stock for is not made, and the others are
  where they would be on a larger stock. *The whole stock* therefore
  reaches the stock's edges with the cutter's edge, along each pass,
  and within a spacing of them across the passes.
- **The depth limit breaks a pass only where the floor is not the
  models' own bottom.** Upstream's rule is that a subtract's floor
  breaks a pass and the operation's own bottom never can. Here a pass
  is broken where the cutter on the models alone (`Surface::model_grid`),
  with the stock to leave, would be under `Surface::floor_z_mm`, when
  that floor is a Pocket's or the stock's bottom: riding along it would
  cut nothing the model has. Where the floor is the models' own bottom
  the cutter beside a model stands on it, which is how the margin of
  *Around the model* finishes a model's sides to their foot. A tab's
  footprint is always cut, at the tab's top.
- **The stock to leave is on a tab too**: the tab is in the grid, and
  the leave is added after the drop. Upstream clamps to the tab's top
  itself.
- **Every move is held above the surface all along it, by a drop over
  each step** (`Probe::follow`; upstream's `surfacePathCliffs.ts` is
  not ported). Upstream adds a point between two samples only where
  the straight move runs a quarter of a cell under the surface, and
  looks only at moves whose ends differ in height: 0.06 mm for a 6 mm
  tool, where S24 allows 0.01 mm. Here a pass is a point every 0.03 mm
  (`FOLLOW_STEP_MM`), and the drop is asked not at the points but over
  each step between two of them ("The drop"). A point is as high as
  the two steps it joins ask. On a step both its ends are then at or
  above what the step asks, so the straight move between them is, and
  no point of the cutter is under the surface anywhere along the pass:
  nothing is assumed of the surface between two heights, and there is
  no rule for a cliff. A wall is crossed in one step, on a move that
  rises its height in 0.03 mm and is fed as a plunge (S26). The samples
  at `max(cell, min(spacing, R / 2))` remain what the floor's changes
  and the depth limit are judged at; since those are judged on the
  grid, which is above the fine cells by up to its cell's rise, the
  ends of a stretch that the fine cells put on a floor that is not the
  models' own are cut off it.

  *As first built in slice 11* the height was read at points every
  half cell, the middle again wherever three in a row were not in a
  line, and what still jumped a sixteenth of a cell apart was squared,
  up at the lower point and across. A diagnostic
  (`where_the_ride_comes_from` in the strategy's tests) took the ride
  of a 6.35 mm end mill on the cone apart at its worst place, 0.47 mm
  straight up: 0.27 from the grid's cell (0.16 from a cell holding its
  highest, 0.11 from measuring to its nearest point), 0.09 from the
  straight moves between points half a cell apart on a surface that is
  steps, 0.11 from the squaring of those steps, nothing from the
  merging, the leave or the floor. The sweep that measured it added
  0.06 of its own, and 0.30 over the cone's apex, which its 289 probes
  miss: that, and not the generator, is what put the trial of a 0.1 mm
  cell over its own bound.
- **Points are merged by height, and never under.** After the pass is
  followed, it is replaced by as few straight moves as pass over every
  point by no more than 0.004 mm and under none, measured straight up
  and down, in place of the 0.001 mm from the line: a tolerance
  measured across a steep move would let it slide sideways into a wall,
  and one that let a move under a point would let it under the surface.
  A move ends on a point of the pass wherever one at least half as far
  along holds it up, so a slope ends at the corner of the flat it
  meets; over a rounded top, where every point is under the chord
  between its neighbours, it ends above the last point it stands in
  for, and the moves run along a line laid over the points. No move is
  higher anywhere than the pass's highest point, so a flat top nothing
  stands above is cut at its own height exactly; the first and last
  points of a pass are kept as they are. A flat is two points and a
  slope two.
- **How near the cut is to the model** (acceptance 178). The cutter is
  never under the true contact height, and above it by no more than a
  cutter `√2 · f + step` wider in plan would be, 0.083 mm at most with
  the 0.04 mm fine cell and the 0.03 mm step, and 0.004 mm for the
  merging: that far off a wall, and `m` times it above a slope `m`.
  Measured on the dome, the cone and the wedge with the four cutters at
  0°, 30° and 90°, with the cutter's true shape against the closed
  form: under the shape nowhere (10⁻⁶ mm allowed); off it by at most
  0.074 mm along the surface's normal (0.10 allowed) and 0.073 mm
  straight up where the surface climbs at 45° or less (0.10 allowed).
  Straight up over a steeper face is not a measure of what is left on
  it: on the dome's lowest band, which climbs 10 mm a millimetre, it is
  up to 0.16 mm for a cutter 0.07 mm off the face. Before the fine
  cells the same sweep gave up to 0.49 mm along the normal and 0.49 mm
  straight up.
- **A link that stays down follows the surface.** Whether it stays
  down is the test above, with upstream's cushion. A link that passes
  it is then followed as a pass is, never below its own straight line
  (which is what the kept material was tested against), and ends
  straight down onto the pass it joins where its last step asks more
  than the pass's first point: with the cushion alone it could be half
  a cell under the surface, 0.19 mm for a 6 mm tool, which S24 does
  not allow a cutting move.
- **A link that stays down stays inside the domain**, within 0.005 mm:
  round a shape or a model it keeps out of, the straight line between
  the ends of two passes would cut the corner of what is kept clear
  (S25). Upstream asks this only of a slope range. It is tested every
  half cell, at most 256 times; a link that would need more lifts.
- **Scallop height.** A ball nose's sets the spacing; a tapered ball
  nose's does while the ridge is inside its ball (`h < r_tip · (1 −
  sin(taper))`), the rule the bullet below gives for the other two
  strategies. Past that, and for an end mill and a V-bit, which have no
  ball, the passes are spaced by the stepover and
  `surface_scallop_not_used` says so with the spacing used. Zero, less,
  and a height not below the ball's radius (a ball nose's, a tapered
  ball nose's tip's) are `SurfaceScallopOutOfRange`.
- **What is not built is refused by name**: Waterline and Constant
  scallop (`SurfaceNotBuilt`), a slope range and a cleanup that asks
  for a pass (`SurfaceOptionNotBuilt`, since removed). A cleanup with neither pass
  asked for is nothing asked. (All built since slice 18: the cleanup is
  cut before any strategy's passes, "Cleanup" below.)
- **Bounds on the work**, each a typed error (`SurfaceTooFine`) raised
  before the work is done: 100 000 passes; 40 million heights read
  along them (1 200 m of passes at the 0.03 mm step), and 10 million
  moves after merging; and 10¹¹ cells weighed, reckoned beforehand as
  every cell of the grid under the cutter at every height and counted
  again as the passes are cut. Slice 21 measures them on the test
  parts. Measured in the tests' build (optimised), before the fine
  cells and after: the cone case 5.6 s and 3.5 s (4 386 and 5 537
  cutting moves), the block case 0.07 s and 0.16 s (248 and 252), a
  150 × 100 mm relief of 120 000 triangles with a 3.175 mm ball at a
  scallop of 0.05 mm 0.8 s and 3.7 s (74 720 and 64 478), and a
  300 × 200 mm one at a spacing that asks four million cells 12.7 s and
  24 s (365 906 and 425 889). A height weighs 150 to 450 cells.
- **Conventional and Climb** are as the bullet above has them, and
  `conventional_cuts_every_pass_one_way` derives the sense from the
  spindle's turn at four angles: on the uncut side of a clockwise
  cutter the edge's velocity, `ω × r`, is along `+u`, with the tool's
  travel, when the tool goes toward `+u`.
- **Parity** (open question 2; `crates/dc-cam/tests/surface_golden.rs`,
  `tests/golden/surface-{block,cone}-parallel/`). The layout of both
  fixtures is PureCutCNC's exactly: every pass's line and the end it is
  cut from to 10⁻⁶ mm, and every link staying down or lifting as
  PureCutCNC's does. The cone's heights are never below PureCutCNC's
  and at most 0.075 mm above, by the apex, where PureCutCNC's cell
  centres are under the cone (bound 0.08, from 0.09; 0.066 mm a
  millimetre and more from the apex). The block is flats and walls: its
  heights are equal on the flats, and at a wall the two profiles are
  within 0.8 mm as curves (0.745 measured; from 1.3) on all passes but
  one, where the cutter's edge is 0.06 mm inside a boss that DreamCarve
  climbs and PureCutCNC cuts into, 5.08 mm apart; its strict assertion
  is ignored with that figure and is the maintainer's to settle. Both
  cases are also swept against their models' own triangles: the cutter
  is in neither anywhere. Two things had to be set up for the layouts to be
  comparable at all, and each case's README says so. The model is
  placed mirrored in Y, because both programs start at their lowest Y
  and PureCutCNC's is the far edge on the machine [M12], which puts
  every pass of one between two of the other. And the boundary is
  *Inside shapes* with the shape PureCutCNC cuts within, its model's
  stored outline, since *Around the model* here reaches the cutter's
  radius past it. The fixtures are in inches; none of the constants a
  parallel finish reads in project units binds in either.

### The slope range

As built in slice 15 (`dc_cam::surface::slope`, a port of
`finishSurfaceSlope.ts` [F2]; read by `parallel`, and by slices 16 and
17).

- **The range.** `SlopeRange::of(op, slope_min_deg, slope_max_deg)`:
  neither end set is no filter, one end unset is 0 or 90, both ends
  are included (to 10⁻⁸°). Anything else is
  `CamError::SurfaceSlopeInvalid`, validation's `surface_slope_invalid`
  as the generator refuses it; it is never read as no range.
- **What is measured** is the slope of the cutter-location surface, on
  the surface's own grid (`Surface::grid`, the cell `asked_cell_mm(R,
  spacing)` gives): one height a cell, the cutter's location over the
  cell's middle by upstream's kernel (each cell weighed by the distance
  to its middle; not `drop_tip_mm`, whose nearest-point rule is for
  never cutting the model and would put the mask's edge a cell's
  diagonal further uphill). A cell's slope is `atan(hypot(dx, dy))`,
  each the larger one-sided difference on its axis; a cell beside one
  with no height has none and is out. Not the fine cells of `Refined`:
  their cells are not placed alike under the points a slope is read
  at, which is ±5° of noise at 45°, and reading them would make every
  tile of the area, the ones the range leaves out among them. The
  module's notes have the argument.
- **The mask is whole cells**, kept as the cells and as upstream's
  merged rectangles on the cells' edges (`SlopeDomain::rectangles`).
  More than 50 000 rectangles is `CamError::SurfaceSlopeTooComplex`
  (upstream warns `finishSlopeTooComplex` and cuts nothing). No polygon
  is made of them: a point is in the domain when it is in a cell that
  is (`contains`, `holds` with a slack), and a segment when every cell
  it crosses is (`segment_stays_inside`, `link_inside`), each cell
  taken with its edges.
- **Parallel.** The passes are laid out over the boundary's domain as
  without a range (upstream lays them out over the mask's bounds), and
  each stretch of a pass is cut down to `SlopeDomain::spans`, where
  alone a point on a cell's edge is in one cell only, the one above or
  to its right: passes a whole number of cells apart run along the
  grid's lines, and the two halves of a range must not both cut one. A
  pass breaks where it leaves the range; it is never clamped, ridden
  or lifted across. A link stays down only if `link_inside` holds as
  well as every test it already passed; else the tool retracts.
  Nothing else changes: the heights are the fine cells' as before.
- **Empty.** No cell in the range, or none where the cutter's centre
  may be, is `surface_slope_empty { slope_min_deg, slope_max_deg }` and
  no moves. A boundary that leaves nowhere to cut whatever the range
  is still `SurfaceEmptyBoundary`.
- **Measured.** On a hemisphere of radius 12 with the 3.175 mm ball
  (cell 0.198 mm), 0–45° and 45–90° share every pass line with no gap
  and no overlap, and meet from 0.59 of a cell inside the 45° circle of
  the cutter's location to 1.13 outside it (0.12 and 0.22 mm). With
  0–30°, no cutting point is where an independent centred-difference
  slope of the ball's location, from the dome's closed form, exceeds
  30° within two cells. The S24 sweep with a range set is under the
  shape nowhere (10⁻⁶ mm) and within 0.075 mm of it, as without one.
- **The safety pass** asks, beside `Surface::domain`,
  `surface.slope_domain(op, asked_cell_mm)?`: `None` for no range,
  else `SlopeDomain::holds(p, slack)` at every cutting point, links
  among them (S25).

### Surface Finish: Waterline and Constant scallop

Ports of [E] and [F] on `Surface::section` and the grid, with:

- The ring offset is `R + leave` for every tool, as upstream; contact
  projection (a ring's vertices dropped onto the surface) runs when the
  stock to leave is zero.
- Ring direction: the side the tool is on is found geometrically as
  upstream does; then, for a clockwise spindle in Y-up, Climb is
  clockwise round material the tool is outside of and counter-clockwise
  inside a hollow; Conventional the reverse. This is the 2.5D Profile's
  rule (`dc_cam::profile`), reused, not upstream's table [M6].
- Adaptive refinement stays on with *Inside shapes* (upstream turns it
  off under any region): its bands are clipped to the domain like any
  ring. If slice 16 finds that unsound it follows upstream and says so
  in the panel.
- Scallop height for a tapered ball nose uses its tip radius, valid
  while the scallop is inside the ball: `h < r_tip·(1 − sin(taper))`;
  past that the stepover is used and a hint says why. As built
  (slices 11 and 17, held across both strategies in slice 18 by
  `a_tapered_ball_nose_uses_its_tip_radius`): Parallel and Constant
  scallop share `parallel::Setup`, whose spacing follows this rule, and
  the hint is `surface_scallop_not_used` with the height the ball ends
  at. Waterline's step-down follows it too (after the merge of slices
  17 and 18): a tapered ball nose's spacing is bounded the same way
  before `spacing · sin(slope)`, and past the bound the step-down is
  the field's, with the same hint
  (`a_tapered_ball_nose_steps_down_by_its_tip_radius`).
- Constant scallop's piece order sorts by `(level, min y, min x)` in
  Y-up; it differs from upstream's only in which edge is first [M13].

As built for Waterline in slice 16 (`dc_cam::surface::waterline`):

- **Every ring is on the cutter's contact height**, whatever the stock
  to leave: `z = max(drop + leave, level − h(R), floor)`, the drop read
  over each 0.03 mm step as a Parallel pass is (`Refined`). A ring
  never dips below where its rim is at its level, so a flat cutter's
  ring beside a wall is at its level, and a ball's comes down onto a
  slope by up to its radius (upstream's limit for a ball, every
  cutter's here). Upstream projects only with nothing left and cuts at
  the level otherwise.
- **Amended after the merge of slices 17 and 18: a ring falls at most
  the cutter's radius.** The rule is now
  `z = max(drop + leave, level − min(h(R), R), floor)`. With `h(R)` a
  tapered ball nose (rim 18.37 mm above its tip) fell to the floor
  beside every wall: on the 10 mm boss its eleven level rings were
  the same ring on the floor, cut once. Upstream's `ring.z − R` for a
  ball is now the most any cutter falls, so a ball, a flat end and a
  V-bit of 90° or wider are unchanged. A cutter taller than it is wide
  stands where, its tip that far below the level, its flank clears
  what is above the level by the stand-off: each level's cumulative
  section grown by the cutter's radius at its height above the tip
  (`ρ(R)` at the level, widening along the straight flank to `R` at
  the rim), built level by level (each level's grown by its rise times
  the flank, joined to its own section, held within `R − ρ(R)` of it)
  and then grown by `ρ(R) + leave + stand-off`. Only the plan moves;
  the height is still the drop, so the safety contract is unchanged
  (`every_cutter_cuts_a_ring_a_level_on_steep_sides`).
- **The ring stands off the section** by `R + leave` and by what the
  fine cells may overstate a wall in plan (`√2 · fine cell`), the
  thinning (0.005 mm), the flattening (0.005 mm; after slice 21 the
  arcs' chords within 0.003 mm and the ring's corners in line within
  0.002 mm of the chord they are left out of, as Constant scallop's
  curves) and 0.003 mm: about 0.07 mm. Without it a ring beside a
  vertical wall is held up by the wall's top. *Around the model* reaches that much further for a
  Waterline. Round joins, not upstream's mitres.
- **Added rings, one scheme**: a level's area less the areas of the
  level above inside it is a band, filled from its outer ring inwards a
  spacing apart until nothing is left; a top, with nothing above, is
  filled to its middle and touched there. Tops and the areas at a
  flat's own height are filled whether *Adaptive* is on or off
  (functional 144; fixed after the book's writer found them filled only
  with it on, as upstream does); every other band only with it on. No tip stacks, no
  terminal caps, no coarse ring suppressed. The heights are the drop's,
  not interpolated between levels. Stays on with *Inside shapes*.
- **Order**: the areas form a tree by containment, cut depth first, one
  boss from its top to where it joins the next, the added rings of an
  area innermost first and then its own ring; links are Parallel's.
- **Limits**: 10 000 levels (`SurfaceTooManyLevels`), 2 000 rings a
  level and 40 million heights along the levels' rings
  (`SurfaceTooFine`), 50 000 corners a level after thinning
  (`SurfaceTooDense`; 12 000 before 2026-12-11, "Sections"); the
  added rings are spaced wider to fit the heights the levels leave
  (`surface_refinement_coarsened`) and stop at 20 000
  (`surface_refinement_truncated`).
- **Both ways is refused** (`SurfaceRingDirection`) and not offered by
  the panel for a Waterline; choosing Waterline for a finish set to
  Both ways sets Conventional, the default, in the same undo step
  (`editor::surface::with_a_ring_direction`), so Direction is never left
  with nothing chosen; a ball nose with a scallop height takes
  its step-down from it (`spacing · sin(slope from)`, at 30° when
  *Slope from* is empty **or 0°**: upstream's `finishSlopeMin ?? 30`
  takes 0° as it is and comes to a step-down of 0, which was refused
  as invalid; a least slope of 0° is every slope, as none is, and the
  flats have rings of their own; `surface::scallop_step_down_mm`, which
  the editor's Step-down field shows). A step-down under 0.01 mm
  (`MIN_WATERLINE_STEP_DOWN_MM`), typed or from a scallop height at a
  slope of a degree or so, is `CamError::SurfaceStepDownTooSmall`.
  While the scallop height sets it, the editor's Step-down field is
  read-only and shows that step-down in its place (`scallop's:
  0.3841 mm`, shortened from `scallop height's:` so it fits the field
  at the panel's width, `editor::surface::step_down_set_by_scallop` its tooltip),
  as the Stepover gives way to the spacing the scallop height sets.

As built for Constant scallop in slice 17
(`dc_cam::surface::{field, constant_scallop}`):

- **The field runs on the surface's own grid** (`Surface::grid` at
  `min(R / 8, spacing / 2)`, at least 0.02 mm), one cell a node, the
  height of each the cutter's tip by upstream's kernel (each cell under
  the cutter weighed at its middle, as the slope range is), without the
  stock to leave, which cancels. Not the fine cells: the field must
  place a curve to a fraction of the spacing, which a cell of half the
  spacing does, and a node on the fine cells would make every tile of
  the area and cost a third or more of the passes' drops again. The
  passes' heights come from the fine cells (`Refined`), as every
  finish's do. The slope range is measured on the same grid, so its
  cells and the field's are one.
- **Dijkstra with a binary heap**, ties to the lower cell; 16
  neighbours; seeds are the valid cells beside an invalid one. A grid
  coarser than the spacing (the cell limit can make it so) is
  `ScallopSpacingTooFine { spacing_mm, cell_mm }`, before any work.
- **Curves are directed and joined by the side of the square they
  cross**, not by points hashed to a tolerance; the saddle is
  upstream's mean rule. A curve has the side farther from the seeds on
  its left; **Climb cuts it so** (counter-clockwise round a dome's
  crown), Conventional the reverse: upstream takes each curve as one
  the tool is inside, and climb has the material on the tool's right.
- **The first pass is the domain on the stock, 0.005 mm inside it**,
  its arcs as chords within 0.001 mm. With a slope range the range's
  own edge is not a pass: the field's seeds are there.
- **Heights and breaks as a Parallel pass's**: every 0.03 mm step, each
  point as high as both its steps ask, the floor under it; a pass
  breaks off the surface's area, where the floor changes (a tab), where
  the cutter would stand on a floor that is not the models' own, and
  at kept material. Collinear pieces of a curve are one stretch, so a
  straight curve is merged as one move.
- **Order**: the planned first (level, lowest point, closed first,
  points), then the pass whose entry is nearest the tool in space: any
  point of a closed pass, the start of an open one. **Open passes keep
  their direction**; upstream reverses one when its far end is nearer.
  Links are Parallel's, reaching 12 spacings (upstream's).
- **Errors and warnings**: Both ways is refused
  (`SurfaceScallopDirection`) and not offered by the panel. Upstream's
  `constantScallopEmpty` is `surface_slope_empty` with a range,
  `SurfaceEmptyBoundary` when the boundary leaves nowhere, and
  `surface_no_depth` when every pass stands on another floor or in kept
  material. Limits: 4 million field cells, 100 000 curves, 10 million
  points of curves, 40 million heights along the passes, 10 million
  moves (`SurfaceTooFine`, each named).

### Cleanup

When `cleanup` is set, the finish's toolpath begins with [I]'s walls
and floors on the terraces a rough with the same targets would leave:
the levels are taken from the nearest enabled Surface Rough before it
that shares a target (its stepdown and leaves), or the finish's own
stepdown when there is none. Then the strategy's passes.

As built in slice 18 (`dc_cam::surface::cleanup`):

- **The terraces are the rough's own areas**, made by `rough`'s level
  code (`rough::terraces`), not derived again: its levels, flats,
  sections, shadow under an overhang and tabs. With no rough the same
  code runs for a rough with the finish's tool, step-down, boundary and
  leave. What the rough protects at a level is `P`, its boundary less
  its clearable area.
- **A pass is `R + leave + stand-off` from `P`**, the finish's radius
  and leave (so the rough's skin comes off) and a Waterline's
  stand-off, and at the rough's level less the rough's axial leave plus
  the finish's, never below the floor. After a rough it stays inside
  the rough's centre area grown by the difference of the two
  clearances (plus 0.01 mm), so it never reaches stock the rough did
  not open; always inside the finish's domain and on the stock. A
  finish with a cleanup reaches as far past its models as a
  Waterline's does (`leave + stand-off + 0.005`), so the wall pass at a
  model's foot is in the domain; a Waterline with a cleanup has one
  domain whichever asks, and its strategy is cut without the option.
- **Walls**: the outlines of `P` grown by that clearance; going down,
  a path that shares half or more of its area or box with one above is
  the same wall (upstream's columns), and each is cut once, at its
  deepest level. Only the models' (and tabs') walls: a recess's and the
  boundary's are not cleaned.
- **Floors**: at each flat level and the floor, the area left less
  what a deeper such level covers, where it touches the targets'
  outline (or a recess at the floor), in rings a spacing apart from the
  edge in; the edge is not cut where a wall pass of the level runs.
  Rings only: not the Pocket code, whose arcs a finish may not write.
- **Heights**: every pass is followed as a Waterline's ring is
  (`lifted_over_mm`, a step at most 0.03 mm where the surface asks more
  than the level), on the fine cells of the strategy's own cell, so
  every point is at or above `Refined::drop + leave` by construction;
  on a flat and beside a wall the pass is level.
- **Tools**: an end mill for both passes, a ball nose for the walls;
  the rest is `SurfaceCleanupCutter` (a ball's floor leaves scallops;
  a V-bit's and a tapered ball nose's clearance is the shank's).
  The panel offers only what the tool cuts (after the merge of slices
  17 and 18; `dc_app::editor::surface::cleanup_cut_by`): with a ball
  nose Floors is absent, as a field a tool does not use is, and *After
  roughing* switched on asks for the walls alone; with a V-bit or a
  tapered ball nose *After roughing* is absent. Choosing a tool turns
  off, in the same command, a pass it cannot cut (a cleanup left with
  neither is none). A pass a file still asks for shows, so it can be
  cleared; the generator's refusal stays as the last defence.
- **Order and links**: levels top down, at each the walls (closed
  first) then the floor's rings, each nearest; links stay down within
  a level inside its floor area and two spacings; between levels the
  tool goes to safe Z. Both ways cuts the rings conventional.
- **Bounds**: the floors' rings, 100 000 (`SurfaceTooFine`, `cleanup
  passes`, counted before they are made); the strategy's limits on
  heights and moves.
- Upstream's warnings for both passes off, a stock to leave and no
  contour are not raised.

### Feeds (S26)

Every cutting move gets `descent_feed_mm_min(a, b, F, P)`: with `L` the
move's 3D length and `dz = a.z − b.z`, `F` when `dz ≤ 0`, else `min(F,
P × L / dz)`. A straight plunge is `P`; a move steeper than the tool's
`P / F` is slowed so its downward speed is `P`. Rough's ramp and helix
entries already do this in `entry`. A tool with no plunge rate fails
export as ever. Upstream runs every surface move at `F` [D, feeds]. As
built it is the formula `entry::plunge_limited_feed_mm_min` has, without
that function's thresholds: a descent that is not a number is fed at the
lower of the two rates.

### The safety pass

`dc_gcode::material` gains `Material::Surface`, built by
`Surface::of_*` from the project. For every cutting block of a surface
operation's span, sampled every `R / 4`:

- **S23:** `z ≥ max(0, floor_at(p)) − tol`.
- **S24:** `z ≥ drop_tip_mm(grid, tip, p) + leave − 0.01`, on the
  generator's grid. This holds the written program (rounding, arcs,
  offsets) to what the generator meant; that the grid is never below
  the model is `HeightGrid`'s own property, tested against exact
  shapes.
- **S25:** `p` inside the domain grown by 0.01, and `Kept::clear_at`.
- Rough: S23 and S25, and S24 with a flat tip.

As built, what a Parallel finish gives this pass to check: at every
point of every cutting move, link and plunge the tip is at or above
`Refined::drop_mm + leave` on `Surface::refined(asked_cell_mm(R,
spacing))`, the surface the generator itself dropped its cutter on,
and under it by nothing but rounding (the generator's moves are at or
above the drop over each whole step, which is at or above the drop at
any point of it). So S24's check for a finish is `z ≥ drop_mm(p) +
leave − tol` with `tol` what the written program's rounding can take
off a height, 0.001 mm for three decimals, and not the 0.01 mm above;
`drop_tip_mm` on the grid is higher than the generator's own heights
and would refuse a sound program. Its points are in `Surface::domain`
and a radius inside the stock's edges, and a link within 0.005 mm of
the domain; a pass is broken where the models are under a floor that
is not their own, so the floor is ridden only where it is the models'
bottom or a tab's top. The spacing is from the scallop height or the
stepover as "Surface Finish: Parallel" has it.

New `ExportError`s `BelowSurfaceFloor`, `InsideModel`, `InKeptMaterial`
name the operation, the line and the point. Arc fitting is skipped for
a surface operation's span: its passes are short 3D segments, and an
arc fitted in plan would leave the surface (functional 150). S26 is checked in tests on
emitted feeds, not at export.

As built in slice 12 (`dc_gcode::material::surface`), where it differs
from the above:

- **A finish is read every 0.03 mm, not every `R / 4`**: at both ends
  of every cutting block and every `FINISH_STEP_MM` between (a quarter
  radius if that is less), the step the generator reads its surface at.
  The generator holds a move above the drop over the whole of each of
  its steps, so a sound program passes at any point of a move; the
  surface is cells 0.04 mm or less across, so points 0.03 mm apart read
  every cell a move's axis crosses. At each point, in this order: S23
  against `max(0, floor_at(p))`; S25, `Surface::domain_holds` and
  `Kept::clear_within`; S24 against `Refined::drop_within_mm + leave`. A
  point at or above the stock top is not asked S24: nothing there is
  material.
- **The tolerances are the program's rounding and nothing else.** A
  written point is its toolpath point rounded to the last decimal
  place, half a unit on each axis at most (measured on the six
  post-processors: 0.000500 mm in millimetres, 0.001268 mm in inches).
  In height, S23 and S24: half a unit and 10⁻⁶ mm, so 0.0005 mm and
  0.00127 mm with the bundled formats, never more than 0.01 mm: a
  format that cannot hold that (inches to three places, half a unit
  0.0127 mm) is refused. In plan, for a finish: half a unit on two
  axes, 0.00071 mm and 0.0018 mm, given to the drop and to the kept
  test, which are taken no stricter than at any point that near
  (`drop_within_mm`, `clear_within`): without it a flat cutter's edge
  rounded across a fine cell's side reads a cell the generator did
  not. The domain is grown by 0.006 mm (the 0.005 mm a link that stays
  down may pass outside it, the 0.001 mm of the booleans) and that
  rounding.
- **A rough is not held to `Surface::domain`**, which for a rough is
  where a centre could be before the level code insets it and is wider
  than anything cut. It is held, block by block and whole (a line or an
  arc, not points), to the areas of its levels,
  `dc_cam::surface::surface_rough_areas`: what the generator clears at
  each level, made from the project by the code that makes them for the
  generator and before any path is laid. A block passes when its path
  is in a region of a level at or below its lowest height, the radius
  and the radial leave from every edge, exactly as S9 holds a Pocket's
  (one unit and the flatten tolerance of slack, and no arc-fit
  tolerance). That is S24 and S25 together, since a level's area has
  everything the models have at or above the level (their section,
  everything protected above, and the plan of their down-looking faces
  between the two levels: "Surface Rough", step 2, as amended), the
  neighbours, the kept shapes, the recess's walls and the stock's edge
  taken off. The pass shared the generator's flaw while a level
  protected sections alone; it no longer does, and
  `a_program_into_a_bulge_between_two_levels_is_refused` holds a
  program where the old rule would have run (0.46 mm, and a tenth of
  it, into a ball's equator) to `InsideModel`. A
  block inside the level's bounds and not its area is `InsideModel`,
  one outside them `InKeptMaterial`. S23 is its lowest point against
  the floor; the kept shapes are asked again of `Kept` every quarter
  radius.
- **Arcs.** The emitter fits none to a surface operation's moves, and
  the pass reads such a span with arc fitting off, so an arc there is
  one of the toolpath's own or S6 refuses it. A finish has none
  (`ArcFitViolation` for one written by hand). A rough's own arcs, the
  Pocket code's round corners at one level and a helix's turns, are
  kept and written as arcs, and held by the same test as its lines.
- **Fail closed**: a surface or a level that cannot be made is
  `Material::Unresolved`; a block whose position is not known, a point
  off the surface's area, a span of another operation or tool, and a
  program of more than 80 million points are `OffMaterial`.
- **Not held, and open:** a rough's levels protect what the sections
  at its own levels show. A model that is widest *between* two levels
  under an overhang (a ball on a stem) has that widest ring cut into by
  up to the bulge between the levels, `step² / (8 r)`, with no radial
  leave. The generator and this check share it; closing it wants the
  model's shadow above each level, not its sections at the levels
  (slice 21 or sooner, the maintainer's to place).

`dc_cam::surface` gained for it: `surface_rough_areas` and `RoughArea`;
`surface_finish_cell_mm` and `FINISH_STEP_MM`; `Refined::drop_within_mm`;
`Kept::clear_within`; `Surface::domain_holds` and `DOMAIN_REACH_MM`.

`surface_finish_outside_rough` (a warning, from `dc_job::build` since
it reads two operations): a finish's domain grown by `R` is not covered
by the union of the domains, grown by their tools' radii, of the
enabled Surface Roughs before it that share its targets. Without it a
finish can meet full-depth stock.

As built in slice 12 (the window half; `dc_job::build::surface`):

- **It is `dc-job`'s warning, not a `dc_cam::Warning`**: it is raised
  in `dc_job::project_checks`, which `build`, `finish` and the app's
  failed-operation path all run, as a `Finding` coded
  `dc_job::FINISH_OUTSIDE_ROUGH_CODE`, from the typed
  `dc_job::finish_outside_rough(project) -> Vec<FinishOutsideRough>`
  (the finish, the roughs counted, how far past, how deep: since
  2026-12-06 the deepest the finish's tool goes below the stock top
  over what is not cleared, dropped on `Surface::grid` and again on
  `Surface::refined` round the lowest place, not the stock top above
  the floor, which overstated it wherever the surface continues beside
  the models or the tool does not reach the floor). It needs
  nothing of `dc-cam` but `Surface::of_finish`, `domain`, `tip`,
  `floor_z_mm`, `stock_top_z_mm` and `warnings`, and
  `surface_rough_areas`.
- **What the finish needs** is its domain grown by its tool's radius,
  on the stock.
- **What a rough clears** is read from `surface_rough_areas`, the
  areas its levels are cut from and its program is held to, and not
  from its `Surface::domain`, which is wider than anything a rough
  cuts. A point of the stock is cleared by a rough when, at one of its
  levels at or above the finish's floor, the rough's cutter (a disc of
  its radius) can be over the point with the whole of itself inside
  that level's `bounds`: the rough's boundary at the level, less the
  models it does not name, and in a recess only the Pockets whose
  floor the level is at or above. So: the radial leave is not counted
  against the rough (it is what the finish takes); the models it names
  are not a bound (where it stops for a model, over it or in a corner
  of it, what is left is its own skin, and uncut material after a
  finish is the gouge check's to show); the stock's own edge is not a
  bound (the corners a round cutter leaves at the stock's corners are
  not counted, which no boundary could be widened to reach); every
  other edge is, and its inside corners are left round by the rough's
  radius. A rough with no level that clears anything at or above the
  finish's floor clears nothing.
- **A rough counts** when it is enabled, before the finish in cut
  order, and shares at least one target with it; several are united. A
  rough whose surface cannot be made clears nothing.
- **A Pocket counts too**, down to its floor: enabled, before the
  finish, no rest Pocket, with a depth, and its floor (`thickness −
  depth`) at or below the finish's `floor_z_mm`, so the finish never
  goes lower than the Pocket went. Its cleared area is its targets'
  closed outlines nested, inset by its tool's radius and its stock to
  leave and grown back by the radius: what its own cutter reached. A
  finish *Around the model* in a recess keeps the recess's walls
  (functional 145), so it is not warned of for passing them, which it
  does not; with a cutter smaller than the Pocket's it is told of the
  recess's corners the Pocket left round, and with no rough at all it
  is not warned of in a recess its cutter has room in.
- **Tolerance.** A finish is warned of when it reaches more than
  0.05 mm (`REACH_TOLERANCE_MM`) past the union: the booleans' and the
  offsets' chords, and the thousandth a rough's ring is wider than a
  finish of its own tool needs. A finish with a smaller tool inside the
  rough's own shapes reaches into the corners the rough left round, by
  `(R_rough − R_finish)·(√2 − 1)`, and is told: the stock is there.
- **Not raised** for a finish that is off, whose surface cannot be
  made, or whose floor leaves it nothing (`surface_no_depth`).
- **Export is open.** While the slice's two halves were built apart
  `dc_job::build` said, as one error of the project's, that no program
  was written for a surface operation; that went when they were
  joined, with `Material::Surface`.

### Links

- **Fingerprint.** `SourceStamp { bytes, fnv1a_64 }` of the file's
  bytes; FNV-1a is `dc_sim::digest`'s, moved to `dc-geometry`. It
  detects change, not tampering.
- **Probing** (`dreamcarve-shell::model_source`): `stat` each source
  (length and modified time). A stat equal to the last one seen costs
  nothing more. A different one is hashed only after two polls agree on
  it, which is how a half-written file is waited out; then the file
  must also read (`read_mesh` or `read_heights`) before it is offered.
  That bookkeeping is `dc_app::links::Links`'s, which reads nothing.
  The CLI keeps nothing between runs, so `model_source::probe` reads
  every source once, whole, and compares fingerprints; whether the
  file reads as a model is found when `model update` reads it.
- **When.** On open, on the window gaining focus, and every 2 s while
  the window has focus and the project has a source
  (`request_repaint_after`). No file-system watcher and no new
  dependency. Reading and hashing run on the picture-import thread.
- **Update** (`dc_job::model::update`): for each model whose source is
  the path, take its body from the re-read file by `source.body`;
  replace the payload and the source's stamp; recompute the outline;
  for each instance of it, keep the transform and `z_top_mm`, and set
  `z_bottom_mm = z_top_mm − new_h × (old span / old_h)` (a heightmap's
  two fields are kept, and its footprint's height follows the width
  only when the picture's proportions changed). Bodies with no model
  are `added`; models whose body index is past the file's are `gone`.
  A file of the other kind is refused whole. One
  `Command::UpdateModels` is one undo step.
- **A recorded path is not trusted** (security review, slice 13). A
  `.dcv` can come from anyone, and `check`, `export`, `model list`,
  `model update` and the window's polling look at what it records with
  no action of the user's. One classifier, `dc_job::model::classify`
  (`InsideProject(parts) | LocalAbsolute(path) | NotFollowed(why)`),
  decides from the text alone, the same on every system and before any
  call to the file system, and `locate` is the only code that makes a
  path of a recorded string. Two separators at the start (`\\host\…`,
  `//host/…`, `\\?\…`, `\\.\…`) are `NotFollowed(Network | Device)`,
  since opening one on Windows signs the machine in to a stranger's
  host or reads a device. One `/` at the start, or a drive with a root,
  is an absolute local path, followed where the system calls it
  absolute. Anything else is relative, split at **both** `/` and `\`,
  and every part must be a `plain_name`: not empty, not `.` or `..`,
  no `:` (a drive, an alternate stream), no control character, not
  ending in a dot or a space, and not a Windows device name (`NUL`,
  `COM1`…, with or without an extension); otherwise
  `NotFollowed(Outside)`. So a part that would restart the path when
  pushed on Windows (`a/C:\x`, `a/\\host\share`) never reaches a push.
  `locate` pushes the names one at a time and then checks the result
  again: the folder, and one `Component::Normal` a part.
  `source_path` records a relative path, with `/`, only when every
  part is a plain name, and the absolute path otherwise, so nothing
  DreamCarve records is refused later. A recorded path that is not
  followed is the validation warning `model_source_not_followed`, at
  `models[id].source.path` (slice 14): the classifier (`classify`,
  `plain_name`, `Recorded`, `NotFollowed`) moved to
  `dc_project::recorded` for it, and `dc_job::model` re-exports it, so
  `locate` is still the one maker of a path.
  `dreamcarve_shell::model_source::{stat_recorded, read_recorded,
  probe}` take the recorded text, never a path, and all go through it;
  `Links::to_probe` leaves such a path out and `Links::state` reads
  `SourceState::NotFollowed`, which is no warning, no offer and nothing
  to follow. What is followed is opened only when it is a regular file
  (a folder, a device, a pipe or a socket is `Missing`): the kind is
  checked before the open and again on the open handle, the open does
  not wait (`O_NONBLOCK` on Unix), and the 256 MiB limit is checked
  from the length and enforced while reading. **Slice 14: the window
  polls with `stat_recorded` and reads with `read_recorded`, and with
  nothing else.** A file the user names is different (`model add`,
  `model relink <file>`, `model update <name> --from <file>`, the
  app's file dialogs): it is read wherever it is. After a relink to a
  network path the source is still not followed, and `--from` is how
  that model is updated. Left open: a local path on a mounted network
  share cannot be told from a disk and its `stat` can stall; Windows
  has no `O_NONBLOCK`, so there the second check on the handle is all
  that covers a device put in a file's place between check and open;
  and a symbolic link below the project's folder is followed to
  wherever it points, as the user's own files are.
- **As built in slice 14** (`dreamcarve_app::shell::links`,
  `dc_app::links`, `dc_app::models::SourceRows`).
  The window's look at the file system is one trait, `Sources`
  (`stat` and `read` of a recorded path, which are `stat_recorded` and
  `read_recorded`; `read_named` for a file from a dialog; `open` and
  `show`), given in `Options` so a test records what was asked.
  `Poller::tick` runs each frame on egui's clock: a poll when the
  project is another, when the window gains the focus, and every 2 s
  while it has it; nothing while it does not. `Links::wants_read` says
  whether this stat is the second to agree, and then the file is read,
  hashed and **always read as a model** on a `dreamcarve-links` thread;
  `Links::seen` is told when it lands. The read file is held while it
  differs from what its models record, so **Update** applies what was
  offered; one not held is read again first.
  **Following** takes each fingerprint once (a failure is said and not
  retried), is announced in the status bar (*Updated automatically. …*)
  and shows the same line with **Undo**. It waits while the Export step
  is open or an operation's targets are being edited: the whole of the
  step, not only the moment of writing, since the plan the user is
  looking at would otherwise be swapped under the button. The Export
  step shows S27's warning in a banner (and that the file is taken when
  the step is left), and the warning is a row of the Warnings drawer,
  after the artwork checks as `check` prints it.
  **The line after an update** stays 8 s, or until dismissed while it
  offers new bodies, which would otherwise be lost with it. A body that
  has gone leaves its model changed for good: that is said once and the
  offer hidden (`ignore`) until the file next changes; S27 stays.
  **Open and Show in folder** (security review). A project can record
  any name beside itself, and a launcher runs a file that is a program.
  `dc_job::model::may_open` offers **Open** only for a path that is
  followed, whose last extension is a model's (`is_model_name`), and
  that this session read whole as a model (`Links::was_read`).
  `shell::links::vetted` then resolves the path (`canonicalize`), and
  requires a regular file, inside the project's canonical folder when
  the path is recorded relative (a link that leaves the folder is still
  polled, as slice 13 decided, and is neither opened nor shown), with a
  model's name after resolution (`tray.stl` → `tool.command` fails).
  `launch` builds the argument vector, one argument a path, no shell:
  `open -- <file>` and `open -R -- <file>`; `rundll32
  url.dll,FileProtocolHandler <file>` and `explorer /select,"<file>"`
  (never `explorer <file>`); `xdg-open <file>` and `xdg-open <folder>`.
  A path that is not absolute is refused. *Show in folder* is offered
  for any followed file that is there: it opens nothing. The Export
  step's own *Show in folder* goes the same way (`launch_folder`).
  Residual: `rundll32`'s handler and `explorer`'s quoting were written
  from documentation and not run; a file that is a model is opened by
  whatever the user's system has registered for its extension; between
  `vetted` and the launcher's own open a file can be swapped.
  **Other fixes with the slice.** `Command::TransformSized` carries the
  models' size locks, so a scale in plan scales a locked mesh's height
  from its top (`TransformInstances` takes `Placement::is_even` as the
  lock); `DeleteInstances` removes a model no definition names any
  more; a `Clip` carries its model, so a paste shares it where the
  project holds it and brings it, with its Top kept, where it does not;
  a model's picture follows a drag's preview.
- **Relinking.** `Command::RelinkModel` replaces what a model records.
  `relinked` keeps the fingerprint of what the model was made from, so
  a file that holds something else is offered as a change.
- **Following.** After a probe, `Links::to_follow` gives the models to
  update without asking; the shell applies them unless an export is
  running, in which case they wait for it.
- **CLI.** `check` and `export` probe once and print `source_lines`
  (code `model_source_changed`; `export` still writes, S27);
  `model update [name] [--add-new] [--from <file>]` is read, `update`, `apply_update`,
  save once, and writes nothing when nothing changed; `model relink
  <name> <file>|--none`; `model list` has a STATE column; `model set
  --follow on|off`.

### Gouges

`dc_job::simulate::design`, for each enabled Surface Finish:
`lower_to(the operation's grid resampled to the simulation's cells,
leave, domain)`. For every visible model instance, whether or not an
operation names it: `keep(model heights on the simulation's grid)`.
Keep-out shapes of a surface operation keep the stock top.

A cell is **gouged** when `min over its 3 × 3 neighbourhood of kept −
H > gouge_mm`, the mirror of uncut's rule, so a wall one cell out of
place is not a gouge. Places are grouped and filtered as uncut places
are; a gouge's operation is the run that last cut its deepest cell
(`cut_by`), which is what names the Pocket that crossed a model.

As built in slice 19 (`dc_sim::{design, compare}`,
`dc_job::simulate::{design, report}`, `dc_app::sim::{job, prefs,
rows}`, `dreamcarve simulate`):

- **`lower_to` is given the finish's surface in the simulation's own
  cell size**, `Surface::of_finish(project, op)?.grid(grid.cell_mm())`,
  not the grid the generator sampled resampled: the generator's cell
  comes from its spacing, which `dc-cam` keeps to itself, and the
  surface, its floor and its domain are the same object either way. A
  cell of the design takes the height of the cell of that grid its
  centre is over (the highest the surface is over it), plus the leave,
  where its centre is in the domain. Beside the models the surface is
  the operation's floor, so a foot the ball could not reach is uncut
  material (functional 151). A surface that cannot be made asks
  nothing.
- **A neighbour where nothing is kept excuses the cell.** The 3 × 3
  minimum is −∞ when any cell of the neighbourhood has nothing kept, so
  the one cell along a model's own edge is never a gouge: a model's
  heights cover every cell it reaches into, and a cutter that passes
  its wall truly lowers some of them. Only cells where something is
  kept are checked, and `kept()` empty (no visible model) checks
  nothing and reports nothing.
- **`Design::keep_regions(regions, z_mm, owner)`** keeps the shapes a
  surface operation keeps out of at the stock top, for the owner
  `KEPT_SHAPE` (`u16::MAX − 1`): they are no model's. Both surface
  kinds' keep-out shapes are kept, enabled operations only.
- **A hidden model is not kept**, even when an enabled operation cuts
  it: what is kept is what is shown (the Model layer draws the visible
  models, as amended 2026-12-06 their own triangles). Its finish still
  asks for its surface, so uncut material is still found on it.
- **A gouge's `Place::op` is a tool run** of the board's plan, where an
  uncut place's is the operation's place in the project's list; a
  `Place`'s `height_mm` is a gouge's greatest depth below what is
  kept. `dc_job::simulate::gouges_by_operation(board, comparison) →
  Vec<GougeGroup>` joins an operation's runs (`op_index`, places, area,
  depth, bounds); `describe_gouges(project, board, comparison,
  gouge_mm)` writes them as `describe_uncut` writes its lines.
- **A Surface Rough does not gouge**, with no leave either: measured on
  the wedge, no cell is under the lowest kept within a cell of it, at
  any threshold. The test is
  `a_rough_with_no_leave_does_not_gouge_a_wedge_and_a_pocket_does`,
  which holds acceptance 192's threshold behaviour with a Pocket across
  the wedge instead. The finish on the hemisphere is likewise 0 mm
  under by the rule, and 0.0003 mm under a cell's own height.
- **`simulate` prints the gouge lines when the design keeps
  something**, after the uncut material's, and not with `--until`,
  which leaves both checks out. `--gouge-over` outside
  `GOUGE_RANGE_MM` is refused, as `--uncut-over` is.
- **`dc-app`** has no `ResultView` type (phase 6 built the Result
  section as functions of `Built`): `SimSettings` gains `gouges_mm`
  beside `uncut_mm`, so another threshold is another simulation of the
  same cut; `sim::{checks_gouges, gouge_rows → Vec<GougeRow { op, text,
  bounds }>, gouge_lines, gouge_summary}` are what slice 20 draws, with
  the strings `sim.gouges.{summary, none, row, no_operation}`.
  `gui.toml`'s `[simulation]` gains `gouges_mm`. The renderer reads
  `UNCUT_FLAG` by its bit, so `GOUGE_FLAG` in `Comparison::flags`
  draws nothing until slice 20 gives it a tint.

As built in slice 20 (`dreamcarve_app::{sim, panels::simulate,
panels::side}`, `dc_app::sim::rows`):

- **The tint** goes the way uncut material's does: `GOUGE_FLAG` is a
  fourth bit of the classes texture (8, beside the two step bits and
  uncut's 4), sent with the changed rectangle; `stock.wgsl`'s globals
  gain `gouge`, the `status.gouge` colour with its 60 % in the alpha,
  and `mode.z`, whether gouges are shown. A cell that is both gouged
  and uncut is drawn as a gouge, with none of uncut's tint under it.
- **There is no switch.** The tint and the list are there whenever
  `checks_gouges` holds; the tint, like uncut's, only on the finished
  stock, since the comparison is of that.
- **With Layers ▸ Model on, the tint is not drawn**: the picture is then
  what was to stay, not what was cut, and a red patch on it would say
  the model is wrong. The list, the threshold and the summary line
  stay, a row's click still frames its places, and turning the layer
  off brings the stock back with its tints. Uncut material's tint has
  been hidden the same way since slice 7.
  *Amended 2026-12-06:* the models are drawn with the stock, so the
  tints are drawn as they always are, on the stock; a model carries
  none. A gouge is stock cut below a model, so with the layer on the
  model stands through the stock there and covers the tint, which says
  the same thing in the model's colour.
- **Result ▸ Gouges** is between the facts and Uncut material: a
  caption, the threshold (*Deeper than*), the rows or *No gouges.*, and
  a note of what is not found (*Within one cell (0.17 mm) of a model's
  edge or of a steep wall, a gouge is not found.*), as uncut material
  says how narrow a place it misses.
- **The threshold refuses** what is not a length or is outside
  `GOUGE_RANGE_MM`, in the field: the error outline and glyph, the
  reason in its tooltip and description, the value kept
  (`experience.md`, "Field problem"). Uncut material's field, phase
  6's, still holds a value to its range without saying so.
- **The summary line**: `sim::summary` ends with *· 2 gouges* (the
  number of places) when the simulation shown found some, through
  `sim.gouges.joined`; `sim::summary_gouges` gives that part alone, and
  the step's title draws it in `status.error`'s text colour. A clean
  job's line is unchanged. The step's mark, the Warnings drawer and
  Export read nothing of it.

### Seeing a model

- **2D.** `dc_job::model::top_view`: a `HeightGrid` of the local model
  at 1024 cells on the longer side, shaded from its gradient with
  upstream's weights [A, top view] and tinted by height through the
  theme's ramp at draw time; drawn by the existing picture pipeline
  under the instance's transform. A heightmap draws its own picture.
  Built on a thread, cached by `Model::key`. The picture pipeline's
  quad gained a placement (the instance's transform) and a second
  texture, the heights, which the shader tints by between
  `model.tint.low` and `model.tint.high` and takes its coverage from;
  a bitmap binds its own picture there and is drawn as before. While
  an instance is dragged its picture stays where it was until the
  release; the outline moves with the drag.
- **3D.** Layers ▸ Model shows `Design::kept` in place of the stock's
  heights, in `sim.model`, through the same renderer. With no
  operations the Simulate step builds the design alone, and then the
  model is shown whether or not the layer is on: an uncut block says
  nothing. `Design::keep` and `kept` are therefore slice 7's; slice 19
  adds `lower_to` and the comparison.
- **3D, as amended 2026-12-06: a model is drawn as its own mesh**
  (ADR-0003's amendment of that day). `Design::kept` is still what the
  checks compare; it is no longer what is drawn.
  - **A mesh pass in the Simulate renderer** (`sim/renderer.rs`,
    `overlay.wgsl` `vs_model`/`fs_model`), in the stock's pass and
    against its depth buffer. A model's triangles are sent once, in
    the model's own space, as a vertex buffer kept by `Model::key`:
    three corners a triangle, none shared, each a place and its face's
    direction (`f32`, narrowed at the renderer's edge; 72 bytes a
    triangle). Each visible instance is one row of a second,
    instance-rate buffer: the matrix `dc_app::sim::model_place` gives
    (the instance's plan transform and its two heights, the map of
    `dc_job::model::world_mesh`) and the map of its faces' directions
    (`normal_map`, the inverse's transpose, so a scaled or mirrored
    copy is lit as it stands). Copies share their triangles, and moving
    a model sends a matrix and no triangle; the buffers are made again
    only when `drawn_key` changes. A heightmap is
    `dc_app::sim::heights_mesh`: the solid under its surface on at most
    512 cells a side.
  - **Nothing is culled and a face is lit from the side it is seen
    from**, since a file's faces are not always wound one way and an
    open skin is seen from inside. The light is the stock's rig, and a
    third light from under the bed (the key's mirror image at half its
    strength) for a model alone, without which every face that looks
    down would be one flat shade.
  - **Sizes.** The largest model a file may hold (2 000 000 triangles,
    144 MB) fits one buffer of wgpu's default limit (256 MiB); at most
    1 GiB of models' triangles is kept at once
    (`MODELS_BYTES_MOST`). Past either, nothing is sent and the card
    says *The models have more triangles than the graphics device can
    draw*, as it says of a grid finer than the device's largest
    texture.
  - **With the stock, not in place of it** (open question 10's answer
    is superseded). The draws are: the bed, the models, the stock, the
    lines, the tool; with Stock opacity under 100 % the stock is still
    last, its veil laid over the models as over the lines. So an opaque
    stock hides what it covers of a model, and a model shows where the
    cut has reached it. The stock is a grid of flat cells and the model
    is smooth, so where a finish has reached the model the two lie
    within a cell of each other; a model is therefore drawn a cell and
    a half toward the eye (`MODEL_PROUD_CELLS`, along the line of
    sight), and stock that stands less than that proud of it is drawn
    as the model. The stock's colouring, its tints, the tool and the
    read-out (which probes the stock, a model in front of it or not)
    are as they are without the layer.
  - **With no run to show** the stock is not drawn: the models stand in
    its outline (twelve lines in `viewport.stock`), with the bed and
    the origin. The read-out and the tool, being the stock's, are
    absent.
  - **Under the bed.** `OrbitCamera::orbit_free` lets the pitch run to
    −90°; the Simulate view uses it while it shows a model, and
    `hold_above` brings the eye back level when it stops. From under
    the bed the bed is not drawn, and the stock gains an underside
    (`vs_bottom`: a quad a cell at Z 0, none where the cell is cut
    through), so it is a solid from there too. The presets are the
    four they were; there is no *Bottom*.
  - **The sheet's preview** of a mesh is the same pass with no stock:
    `ModelImport::preview_mesh`, scaled so its longest side is 100 mm,
    turned by a drag as far as straight below. A heightmap's preview is
    as it was, a stock of its own heights seen from above; without a
    GPU both are the picture from above.

## Module layout

```
crates/dc-geometry/src/{mesh.rs (port), mesh/shapes.rs (test-support), heightgrid.rs (port), affine3.rs, digest.rs (moved from dc-sim)}
crates/dc-project/src/{model.rs (+ models, ModelId, the two operations), model_data.rs (payloads, local_mesh, local_heights; port: the turn), migrate.rs (v32_to_v33), validate.rs}
crates/dc-import/src/model/{mod.rs, stl.rs, obj.rs (port), threemf.rs, heights.rs (PNG 16-bit, JPEG, TIFF), outline.rs (port)}
crates/dc-cam/src/surface/{mod.rs (Surface), tip.rs (Tip), slice.rs (port), section.rs (port), drop.rs (port), refined.rs (the fine cells), heights.rs (a placed heightmap), boundary.rs, kept.rs (port), feed.rs, scallop.rs (port), parallel.rs (port), slope.rs (port), waterline.rs (port), field.rs (port), constant_scallop.rs (port), rough.rs (port), cleanup.rs (port)}
crates/dc-cam/src/pocket.rs — plan_level / cut_level split out of Setup::cut
crates/dc-gcode/src/material/surface.rs; error.rs
crates/dc-sim/src/{design.rs (lower_to, keep), field.rs (standing), compare.rs (gouges)}
crates/dc-job/src/{model.rs, model/view.rs (port: top_view; world_heights), build.rs (the two kinds, surface_finish_outside_rough), simulate/design.rs, simulate/report.rs}
crates/dc-app/src/{command/models.rs, links.rs, import.rs (ModelImport: the sheet's state), models.rs (Properties of a model), scene.rs (SceneModel: a model's key, box and placement), sim/ (the Model layer, gouges as rows and in the summary line), strings/en.toml}
crates/dreamcarve-app/src/{panels/model.rs (the sheet), panels/model_properties.rs (Size, Top, Turn; Source in slice 14), viewport/models.rs (the pictures), panels/operations (the two kinds), shell/links.rs (polling, the change line), sim/}
crates/dreamcarve-shell/src/model_source.rs
crates/dreamcarve/src/model.rs; cli.rs (Command::Model)
tools/parity/{mesh-export.ts, cases/surface-*.camj}; tests/golden/surface-*/
tests/fixtures/models/{cube.stl, cube-ascii.stl, quads.obj, two-items-inch.3mf, wedge16.png, …} with README (how each was made, and its licence)
tests/fixtures/modellers/<program>-<version>/… (functional 141)
```

The crate graph does not change. `dc-gcode` already depends on
`dc-cam`; `dc-sim` still knows nothing above `dc-project`.

**Dependencies.** New to the workspace: `tiff` (MIT), decode only, for
TIFF heightmaps including 32-bit float; it replaces nothing, and
neither std nor `png` reads TIFF. Listed directly though already in the lock file: `roxmltree`
(MIT OR Apache-2.0). `serde` gains the `rc` feature. No file watcher,
no hash crate, no linear-algebra crate.

## Visual design

`experience.md` is the authority and gains, in the slices that draw
them:

- **The model sheet** follows the drawing sheet: facts on one line
  (*STL · 48 212 triangles · 1 body · 3.2 × 2.4 × 0.4, no units*), the
  choices, a preview drawn by the Simulate renderer at Draft, a
  primary button that says what it adds (*Add 1 model*). Units is
  outlined in red until chosen, with the reason inline.
  As built: the preview is a second `StockRenderer` holding the model
  as a stock of its own heights (since 2026-12-06 a mesh is drawn as
  its own triangles and can be turned over: "Seeing a model"), in
  `sim.model`; **it turns by a drag
  and does not turn by itself**, since a picture that never stops
  moving keeps the window drawing and the test harness never settles.
  Where the window has no GPU it is the shaded, tinted top view.
  Units is a two-way control with neither side chosen, not a dropdown.
  **A dropped PNG or JPEG is a picture**, for the Add picture sheet, as
  before; that sheet's *Add as a model instead…* hands it to the model
  sheet, and so does choosing it from *Add model*. A dropped mesh or
  TIFF opens the model sheet.
- **The change line** is in place, never a dialog (the maintainer's
  rule for phase 4 on): a `status.info` strip at the top of the Design
  step's panel and on the model's row, *tray.3mf has changed* with
  **Update** and **Ignore**; after an update it reads what changed for
  8 s with **Undo**.
- **Properties** of a model: Size (three fields and a lock), Top with
  Bottom read back, Turn (two fields, ±90° buttons, Reset), Source
  (path, state, Show in folder, Open, Relink…, Update automatically).
  As built in slice 14: the state is one line with a glyph; **Update**
  stands beside *Relink…* while the file has changed, and *Update from
  file…* while its path is not followed; **Open** is off, with the
  reason, for a file that is not a model DreamCarve has read; the
  switch is off for a path that is not followed.
  As built in slice 7: a mesh also shows the units, the up axis and
  the flip it was added with, to choose again; a heightmap shows Width
  and Height with the proportion link in place of the three sizes
  (its depth is White at and Black at; since 2026-12-09 Depth and
  Invert), then Curve and Smoothing.
  Source is slice 14's, under the section.
- **Operations.** A Surface Rough whose two stocks to leave are 0
  shows a hint offering a fifth of the radius of the finish tool that
  follows it (functional 143); it changes nothing until taken. Both
  kinds use the existing Inspector sections;
  Strategy is a three-way control with a small diagram of each, and
  fields a strategy does not use are absent, not disabled.
  As built in slice 12: the rows are `dc_app::editor::fields`' tables,
  as every kind's are, with one group more, **Boundary** (the choice,
  and for *Inside shapes* the lists *Cut within* and *Keep out of*,
  ticked from the project's closed shapes or taken from the selection;
  an open shape or a model is refused at the row). Strategy's three
  cards stand under its row. **`dc_app::editor::surface::BUILT` is the
  one place that says what of a Surface Finish is cut**: a strategy
  whose flag is off is drawn disabled, says *Not available yet*, takes
  no click and is refused by `editor::choose`; the rows of Waterline
  (Step-down, Adaptive), of the slope range and of *After roughing* are
  in the table behind the same flags, and absent while they are off.
  Scallop height is absent for a tool with no ball (unless a file
  holds one, to be cleared), and Stepover while a scallop height sets
  the spacing, which is read back under it. The offer is the
  `status.info` strip with one button, *Leave 0.3 mm*, which sets both
  leaves as one undo step. A new surface operation targets the selected
  models, or the project's only one, and has **no tool**: the user
  picks it, from the cutters the kind cuts with. A shape that is no
  model is refused as a target, at the row and in the target-editing
  bar. The bar says the refusal as an error until the next click:
  `circle-x` and the sentence in `status.error`, on its tint with its
  rule, in place of the accent wash and `target` glyph, which read as
  done (fixed after the merge of slices 17 and 18; the review's `h12`).
- **Tokens:** `sim.model`, `status.gouge` (the error colour at 60 %),
  `model.tint.low` and `model.tint.high` for the 2D picture.
  `status.gouge` is `status.error`'s stroke with the 60 % as its alpha
  (`#C62E2799`, `#F2726A99`): the alpha is the share of it mixed over
  a cell, as uncut material's `status.warning` is mixed at 60 %.

## Test plan

Names are `crate::module::test`; "(port: file)" marks a PureCutCNC test
ported under a name that says what it shows; "(acc N)" the acceptance
test it carries. Exact shapes (cube, cone, hemisphere, wedge, mesa,
mushroom) are built by `dc_geometry::mesh::shapes` behind
`test-support`, each with its height as a closed form.

**Meshes and grids (slice 1)** `dc_geometry::mesh::`
`bounds_follow_the_vertices`, `an_index_out_of_range_is_refused`,
`one_two_and_three_cubes_are_that_many_bodies`,
`cubes_sharing_an_edge_are_one_body`,
`sixty_five_bodies_stay_one` (port: `importedMesh.test.ts`; acc 163),
`a_mirror_reverses_winding_and_a_turn_does_not`,
`a_mushroom_has_an_overhang_and_a_cone_has_none`; `heightgrid::`
`a_grid_is_never_below_the_shape` (property, each exact shape, random
cells), `a_grid_is_within_a_cells_rise_of_the_shape`,
`a_triangle_smaller_than_a_cell_is_not_missed`,
`cells_off_the_model_have_no_height`, `top_at_blends_between_cells`,
`contours_of_a_cone_are_its_circles`,
`the_mask_of_a_cone_is_its_base`. Added while building: what each
constructor refuses, `a_flat_at_the_level_is_inside_its_contour`,
holes and islands in `mask` and `contours`, `affine3::` (exact quarter
turns, order of `then`, mirrors), `digest::the_hash_is_fnv_1a` (moved),
and `mesh::shapes::` (each shape encloses its volume; its closed form
passes through its corners). The round shapes are turned in flat faces
and their closed forms are of those faces, so they agree with the mesh
to rounding.

**Format 33 (slice 2)** `dc_project::migrate::tests::`
`v32_to_v33_adds_no_models`, `models_belong_to_format_33`; `model_data::`
`a_mesh_round_trips_through_base64`,
`up_and_flip_give_each_blocks_bounds_and_no_mirror` (acc 162),
`quarter_turns_are_exact_and_four_make_none` (port:
`modelOrientation.test.ts`; acc 164), `inches_are_25_4`,
`snapshots_share_a_models_payload`,
`gamma_and_smoothing_shape_the_heights_and_not_the_picture`,
`a_half_pixel_is_the_blend` (acc 165); `validate::` one test a new
`Problem`; `tests/fixtures`: `relief_v33_loads_and_saves_the_same` (acc
168).

**Readers (slices 3–5)** `dc_import::model::stl::`
`binary_and_ascii_cubes_are_the_same_mesh` (acc 159),
`a_truncated_file_is_refused`, `solid_at_the_start_can_be_binary`;
`obj::` the ports of `importedMesh.test.ts`'s OBJ cases (acc 160);
`threemf::` `units_and_build_items_place_two_bodies` (acc 161),
`components_are_flattened`, `a_declared_extension_is_noted_and_the_mesh_read`,
`a_required_extension_is_refused_naming_it`, `a_required_prefix_never_declared_is_refused`,
`a_zip_that_is_no_package_is_refused`, `a_zip_bomb_is_refused`;
`heights::` `sixteen_bits_keep_their_levels`,
`png_jpeg_and_tiff_agree` (acc 166), `colour_is_read_by_brightness`,
`a_float_tiff_spans_its_least_and_greatest_value`,
`no_data_and_nan_are_the_lowest_and_counted`,
`a_tiled_lzw_tiff_reads_as_a_stripped_one`, `a_flat_tiff_is_refused`,
`an_oversize_picture_is_refused_from_its_header` (functional 132);
`outline::` `a_cones_outline_is_its_base`,
`a_mushrooms_outline_is_its_cap` (acc 167),
`specks_are_dropped` (port: `stl.test.ts`).

**Placing (slice 6)** `dc_job::model::`
`a_mesh_lands_at_the_corner_with_its_top_at_the_stock_top`,
`several_bodies_make_a_group`, `size_locked_scales_three_and_unlocked_one`,
`top_is_measured_from_the_stock_top_and_follows_the_thickness`,
`a_mirrored_instance_is_the_mirror_image` (port:
`importedModelTransform.test.ts`, the five transforms; acc 164),
`white_at_and_black_at_are_the_two_heights_and_invert_swaps_them`
(since 2026-12-09 `top_depth_and_invert_place_a_heightmap`)
(acc 165), `a_model_records_its_source_relative_to_the_project` (acc
169), `a_profile_cuts_round_a_models_outline_with_tabs` (functional
134); `dreamcarve` `tests/cli/model.rs`: `add_list_set` (acc 193).

**The surface and the drop (slice 8)** `dc_cam::surface::slice::` the
ports of `meshSlicing.test.ts` (cube slice, islands, gap stitching,
open slices stay open); `section::`
`a_meshs_cumulative_section_is_its_grids_contour` (within a cell, on
each exact shape), `an_open_mesh_falls_back_to_the_outline`,
`a_heightmap_over_budget_coarsens_and_a_mesh_is_refused`; `drop::`
`a_ball_on_a_plane_a_wedge_and_a_sphere` (closed forms, never below,
within a cell's rise above), `a_v_a_flat_and_a_tapered_ball_likewise`,
`the_floor_is_the_surface_off_the_model`,
`nothing_is_above_the_stock_top`; `boundary::`
`around_the_model_reaches_one_diameter` (acc 184),
`inside_shapes_keeps_the_cutter_inside`,
`a_pocket_round_the_model_raises_the_floor` (acc 186),
`a_pocket_under_part_of_it_does_not`; `feed::`
`a_level_or_rising_move_keeps_its_feed`,
`a_steep_descent_falls_at_the_plunge_rate`,
`a_plunge_is_the_plunge_rate` (S26). Added while building: the
properties `drop::no_cutter_is_ever_in_a_shape_or_far_above_it` (each
exact shape, each of the four cutters, any cell),
`heights::a_cell_holds_exactly_the_highest_of_the_blend`,
`kept::no_run_puts_the_cutter_in_kept_material` (upstream's box oracle)
and `feed::no_move_is_faster_than_its_feed_or_falls_faster_than_its_plunge`;
`drop::a_cell_is_measured_to_its_nearest_point`, the cell rule and its
limit; `kept::` the ports of `surfaceRetainedMaterial.test.ts` that are
of the cutter-body check alone (the wall top, the pass into a wall, the
ring across its seam) and each cutter against a column; `scallop::` the
ports of `scallopHeight.test.ts` and the tapered ball nose's bound;
`tip::`; `boundary::` the whole stock, a neighbour, a tab, a boundary
that bounds nothing; `section::` a flat at the level, a hole, the
thinning's contract; and in `surface::tests`,
`a_mirrored_instance_cuts_the_mirror_image`,
`several_targets_are_one_surface` and what is refused.

**Rough (slices 9–10)** `dc_cam::pocket::` every existing Pocket test
unchanged and green after the split, plus
`cut_level_equals_one_pass_of_cut`; `surface::rough::` ports of
`roughSurface.test.ts`: `levels_step_down_and_end_on_the_floor`,
`a_flat_gets_its_own_level` (port:
`surfaceStepdown3dFloorLevels.test.ts`),
`nothing_is_cut_under_an_overhang`, `the_envelope_is_one_ring`,
`a_region_bounds_the_cut`, `offset_and_raster_clear_the_same_area`,
`by_area_and_by_level_cut_the_same_moves` (acc 176),
`a_neighbour_is_kept_out_of` (port: `roughSurfaceNeighbours.test.ts`),
`too_dense_a_level_is_refused` (port:
`surfaceStepdown3dDecimation.test.ts`),
`no_point_is_inside_the_model_grown_by_the_leave` (S24, swept flat
cutter against each exact shape); golden `surface-block-rough`,
`surface-model-in-pocket-rough` (acc 177).

**Parallel (slice 11)** `surface::parallel::` ports of
`finishSurface.test.ts`'s parallel cases and
`finishSurfaceCliffs.test.ts` (depth of cut into a step ≤ 0.05), and
`the_cutter_never_enters_an_exact_shape` for all four tips (acc 178,
S24), `passes_are_a_spacing_apart_at_the_angle`,
`plus_thirty_is_counter_clockwise_from_x`,
`conventional_cuts_every_pass_one_way`, `a_flat_is_two_points`,
`a_link_stays_down_only_over_cut_surface`,
`the_floor_breaks_a_pass` (port: `finishSurfaceDepthClamp.test.ts`),
`a_tab_is_ridden_over`, `scallop_spacing_on_a_flat` (port:
`scallopHeight.test.ts`; acc 179),
`a_wedge_as_mesh_and_as_picture_cut_alike` (acc 189); golden
`surface-block-parallel`, `surface-cone-parallel` (acc 183). Added
while building: the ports `a_lower_plateau_beside_a_boss_is_cut`,
`generating_twice_gives_the_same_moves`,
`the_leave_raises_every_cut_by_exactly_itself`,
`a_pass_does_not_cut_across_a_cliff` (the step at 0° and 90°, two
touching models) and `a_pass_drops_into_a_cavity_without_cutting_its_edge`;
`nothing_is_cut_below_the_stock_or_the_floor` (S23, the model inside,
above and through the stock), `the_cutters_body_stays_out_of_a_kept_shape`
and `a_neighbouring_model_is_kept_out_of` (S25, all four cutters),
`a_link_does_not_leave_the_domain`, `every_descent_is_fed_as_a_plunge`
(S26), `the_boundary_bounds_the_cut` (acc 184),
`the_cutter_stays_on_the_stock`, what is refused and warned of, the
three bounds on the work, `points_in_a_line_are_merged_within_the_tolerance`
and `the_sense_agrees_with_the_profiles_rule`; `surface::refined::`
`the_drop_is_between_its_two_bounds`, `a_wall_is_stood_off_by_a_fine_cell`,
`a_stretch_holds_every_point_of_it` and
`what_is_held_does_not_change_a_drop`;
`the_golden_models_are_never_cut_into` (S24 on the two PureCutCNC
cases, against their triangles); the sweep of acceptance 178,
`the_cutter_never_enters_an_exact_shape`, at 0°, 30° and 90°, measuring
along the surface's normal and straight up; two diagnostics that are
ignored and print, `where_the_ride_comes_from` and
`how_long_a_finish_takes`; `dc_job` `tests/build.rs`:
`a_surface_finish_is_generated_and_exported`,
`a_surface_finish_needs_its_tools_rates_and_speed`. The ridges of acc
179 through the simulation wait for slice 19, which gives the
simulation the model.

**The safety pass (slice 12)** `dc_gcode` `safety/tests/surface.rs`:
`a_program_below_the_floor_is_refused` (S23),
`a_program_into_the_model_is_refused` (S24),
`a_program_into_kept_material_is_refused` (S25), each by editing one
block of a good program; `every_surface_fixture_passes_on_six_posts`
(acc 190), `a_relief_above_and_through_the_stock_is_cut_only_in_it`
(S23, acc 190); `descents_are_fed_as_plunges_in_the_written_program`
(S26), `no_arc_is_fitted_to_a_surface_pass` (functional 150);
`dc_job::build::` `a_finish_past_its_rough_is_warned` (in
`dc_job`'s `tests/build.rs`, with
`a_finish_with_no_rough_before_it_is_warned`,
`a_finish_inside_its_rough_is_not_warned` and
`a_finish_in_a_tight_pocket_is_warned`); the Operations panel through
the accessibility tree in `dreamcarve-app`'s `tests/surface_ops.rs`;
`dc_job`
`tests/surface_problems.rs`:
`each_surface_problem_has_its_smallest_project` (acc 187: one project
an error or warning of functional 148, and the phase's fixtures raising
none they should not; the strategies of slices 15–18 add their rows as
they land).

**Links (slices 13–14)** `dc_job::model::`
`update_keeps_placement_turn_scale_and_operations` (acc 170),
`a_taller_mesh_grows_down_from_its_top`,
`the_second_body_alone_is_updated`, `a_new_body_is_offered_and_a_gone_one_listed`
(acc 171), `a_heightmap_keeps_its_depths`; `dc_app::links::`
`the_same_bytes_offer_nothing`, `a_change_is_offered_after_two_equal_stats`,
`a_file_that_does_not_read_is_not_offered`, `a_missing_source_is_missing`
(acc 169), `ignore_lasts_until_the_next_change`,
`following_waits_for_an_export` (acc 172; and in the window, with
`a_focused_window_looks_every_two_seconds`,
`a_path_that_is_not_followed_is_never_touched`,
`a_new_body_is_offered_and_a_gone_one_listed` and
`open_is_never_offered_for_a_file_that_is_no_model`); `dreamcarve`
`tests/cli/model.rs`: `update_equals_the_apps_update` (acc 170),
`check_warns_of_a_changed_source` (S27); `tests/modellers.rs`:
`each_modellers_file_imports_at_its_size_and_updates` (acc 174), which
skips, by name, a program with no exported pair yet: the fixtures are a
person's to export, by `tests/fixtures/modellers/README.md`.

**The other strategies (slices 15–18)** ports of `finishSurface.test.ts`
(waterline cases), `finishSurfaceWaterline{Budget,Plateau,Decimation}.test.ts`,
`constantScallopField.test.ts`, `finishSurfaceConstantScallop.test.ts`,
`finishSurfaceSlope.test.ts`, `finishSurfaceCleanup.test.ts`,
`finishSurfaceNeighbours.test.ts`, `surfaceRetainedMaterial.test.ts`
(the cutter's body out of kept material for every strategy and tip; acc
186, S25), each under a name that says what it shows; and
`rings_on_a_cone_are_circles` (acc 180),
`climb_is_clockwise_round_a_boss` (Y-up, first principles),
`scallops_are_even_on_steep_and_shallow` (acc 181, through `dc-sim`),
`slope_halves_meet_at_forty_five` (acc 182),
`cleanup_cuts_each_terrace_once` (acc 185),
`a_tapered_ball_nose_uses_its_tip_radius`; golden
`surface-block-waterline`, `surface-cone-waterline`.

**Gouges (slice 19)** `dc_sim::design::` `lower_to_only_lowers`,
`keep_is_never_lowered`; `compare::`
`a_wall_one_cell_off_is_not_a_gouge`,
`a_pocket_across_a_model_is_a_gouge_by_that_pocket`,
`gouges_follow_the_threshold`; `dc_job` `tests/simulate.rs`:
`a_finish_on_a_hemisphere_has_no_gouge`,
`a_rough_with_no_leave_does_not_gouge_a_wedge_and_a_pocket_does` (acc
192; drafted as `a_rough_with_no_leave_gouges_a_wedge`, which is not
what a rough does),
`a_groove_too_narrow_is_uncut` (acc 191); `tests/cli/simulate.rs`:
`gouge_over_changes_the_report_and_not_the_picture` (acc 193, on
`tests/fixtures/wedge-pocket.dcv`) and
`gouges_are_reported_only_of_a_project_with_a_model`; `dc_app`
`tests/sim.rs`: `the_gouges_of_a_model_are_rows_with_bounds`; S22 with
a model: `dreamcarve` `tests/gui_equality.rs`
`simulating_changes_no_program` (the relief and the wedge beside the
phase 6 projects), `simulating_changes_no_toolpath_of_a_surface_operation`
and, ignored until slice 12 exports a surface operation,
`simulating_changes_no_program_of_a_surface_operation`.

**The window (slices 7, 14, 20)** `dreamcarve_app` `tests/models.rs`:
`the_sheet_waits_for_units`, `properties_show_size_top_turn_and_source`
(slice 7 has it as `properties_show_size_top_and_turn`; slice 14 adds
Source),
`the_change_line_updates_and_ignores`,
`a_strategy_shows_only_its_fields`,
`the_model_layer_and_the_gouge_list` (acc 194; with S22 in the window:
the program exported with a gouge found is the one a window that never
opened Simulate writes), `a_frame_tints_a_gouge_and_the_gouge_wins`
(skipped with no wgpu adapter); `tests/theme.rs`
`the_gouge_tint_is_the_error_colour_at_60_percent`; the review pictures
are `tests/review.rs`'s `phase7_review`.

**Size (slice 21)** `dc_job` `tests/surface_bench.rs` (ignored by
default, run in the release slice):
`a_4000_square_heightmap_generates_in_budget` (acc 188; 60 s on the CI
runner), with move counts and times recorded in the worklog. As built,
with `relief_test_part_by_strategy`, `lake_test_part_by_strategy` and
`mushroom_field_by_strategy` beside it: 28 s in the tests' build on the
maintainer's machine, so it stays ignored.

## Slices

Ordered; brackets are dependencies. Each ends with the gate green and a
row in `docs/phase-7-worklog.md`. Tests first.

**7.1 Models**

1. **`dc-geometry`: meshes and height grids.** `TriMesh`, `Affine3`,
   `HeightGrid` with conservative sampling and contours, the exact
   shapes, `digest` moved. [—]
2. **Format 33.** `Model` with `ModelSource`, payloads behind `Arc`,
   `local_mesh`, `local_heights`, the definition's `model`, the two
   operation structs with every `each_kind!` arm (generators return
   "not yet" errors, and `dc_job::build` dispatches both kinds),
   migration, validation. [1]
3. **STL and OBJ.** Ported from PureCutCNC (OBJ) and SolidCraft
   (STL); SolidCraft's lines in `NOTICE` and `AGENTS.md`. [1]
4. **3MF.** Ported from SolidCraft, checked against the
   specification. [1, 3 for the attribution lines]
5. **Heightmap pictures and the outline.** 16-bit PNG, JPEG, TIFF with
   32-bit float and no-data (`tiff`, `NOTICE`); `outline`. [1]
6. **Placing, and `dreamcarve model add | list | set`.**
   `dc_job::model`, the source's path and stamp recorded at import, the
   commands, `init` on a model. Built: `Command::{AddModels, SetModel}`
   too, with `SetStock` keeping every model's Top; the `model list`
   column that marks a changed source is slice 13's. [2–5]
7. **The window, models.** The sheet, the 2D picture and outline,
   Properties, `Design::keep` and the Model layer on Simulate, *New
   from model…*, the start screen's example with a model. [6]

**7.2 First surface cut**

8. **The surface.** `Surface`, `slice`, `section`, `drop`, `Tip` for
   all four cutters (the tapered ball nose with them), boundary, floor,
   `kept`, `feed`, `scallop`; `tools/parity/mesh-export.ts`, which
   writes a fixture's mesh for both parity slices. [2]
9. **Pocket, a level at a time.** The `plan_level` / `cut_level`
   split, no behaviour change. [—]
10. **Surface Rough.** The generator, its warnings, its parity cases.
    [8, 9]
11. **Surface Finish, Parallel.** The generator with the fine cells, scallop
    height, the three directions, tabs, all four cutters, its warnings,
    its parity cases. [8]
12. **The safety pass and export.** `Material::Surface`, S23–S26 on
    six post-processors, no arc fitting on surface spans,
    `surface_finish_outside_rough`, the Operations panel for both
    kinds. [10, 11]

**7.3 Linked models**

13. **Update.** `dc_job::model::update`, `UpdateModels` and
    `RelinkModel`, `model update | relink`, `check`'s warning (S27),
    and `dc_app::links::Links` with its tests, which need no window.
    [6]
14. **The window, links.** Probing, the change line, Source in
    Properties, following. The modeller fixtures and their recipes.
    [7, 13]

**7.4 The other strategies**

15. **The slope range.** `dc_cam::surface::slope`; Parallel reads it;
    *Slope from* and *Slope to* in the Operations panel. [11]
16. **Waterline.** [8, 15]
17. **Constant scallop.** [8, 15]
18. **Cleanup, and the tapered ball nose's scallop rule** in Waterline
    and Constant scallop. [10, 16, 17]

**7.5 Checking against the model**

19. **Gouges.** `Design::lower_to`, `compare`'s second flag, the
    report, `--gouge-over`. [7, 10, 11]
20. **The window, the check.** The gouge tint and list, the summary
    line. [19]

**7.6 Release**

21. **Size and speed.** The large-heightmap budget, a profile of each
    strategy on the two test parts, an optimisation only with a
    benchmark. [10–18] *As built:* measured in
    `docs/research/surface-size-and-speed.md`. Same output, faster: a
    region's point test leaves out contours out of reach (a cleanup
    72 → 6 s), a heightmap's fine cells are made without allocating
    (the lake's finish 18.5 → 8.0 s, acceptance 188 38.5 → 28.2 s), and
    the engine's crates are optimised in the dev profile (a relief's
    finish 47 → 3.9 s). Smaller programs: Constant scallop cuts its
    field curves as chords within 0.002 mm (`CURVE_TOLERANCE_MM`), 87
    to 91 % fewer moves on the test parts. Parallel's merge is
    unchanged: no more than 15 % of its points are within 0.005 mm of
    a line. The preview marks a finish's start only where it comes
    down from a rapid. After it: Waterline's rings take the same
    chords (15 to 24 % fewer moves); a finish's link that stays down is
    held to the domain all along it (`Surface::domain_holds_along`),
    not every half cell, which let the mushroom field's cleaned finish
    be refused at export; and the benchmark's parts are made the same
    in every build.
22. **The book and the exit.** The three quick starts, the four
    chapters and the updated ones, `CONTEXT.md`, ADR-0003's amendment,
    `docs/plan.md`, the changelog, the test parts' table, the
    exit-criteria audit. [1–21]

Slices 3, 5 and 9 have no dependency on each other and can run
together, and 4 beside them once 3's attribution lines are in; so can
16 and 17 once 15 is in.

## Open questions

The functional spec's table holds the product questions, all settled.
The design questions below are settled too: the maintainer reviewed
them on 2026-12-01, discussed 2, 8, 11 and 12, and agreed the rest as
written.

| # | Question | Decided |
| --- | --- | --- |
| 1 | Does a model in the project, or the surface abstraction, deserve an ADR? | No new one. Amend ADR-0003: phase 7 needs no solid booleans, because kept material is outlines and heights. The model's storage is a format change with a migration, which ADR-0002 already governs. |
| 2 | Conservative sampling and a finer grid, where upstream samples cell centres at `R / 3`. Finish toolpaths then differ from the goldens by up to a cell's rise. | **Settled 2026-12-01 (the maintainer agreed):** ours. Finish parity compares pass layout (the passes' XY, their order, where links stay down) exactly and Z within the bound each case's README states from upstream's cell and the fixture's steepest slope; rough parity, which is contours and not a grid, stays at 0.01 mm. The exact-shape tests are the authority for Z. |
| 3 | `MAX_SURFACE_CELLS` 4 million (32 MB a grid) and `MAX_TRIANGLES` 2 million. | As stated; slice 21 measures both on the test parts and may move them. **Measured (slice 21), kept:** the relief's grid is 0.4 million cells and the lake's 0.8 million; a field of 48 overhanging mushrooms of 1.15 million triangles roughs in 2.4 s with no level over its corner budget; acceptance 188's 300 mm picture is held to 4 million cells (0.153 mm for the 0.126 mm asked, with the warning) and finishes in 28 s and 327 MB. A finish's accuracy is the fine cells', not the grid's, so a larger limit would cost memory for nothing on these parts. |
| 4 | A heightmap's sections from its grid, where a mesh's are exact slices. | Yes. Turning a picture into triangles would put 2 million of them through the slicer to learn what the grid already holds. |
| 5 | The stored mesh is the file's `f32` numbers with the choices applied at load, not the placed mesh. | Yes: Units, Up and Turn stay editable, an update is a payload swap, and the file is half the size `f64` would make it. |
| 6 | Polling file times every 2 s, or a watcher crate. | Polling: no dependency, no platform differences, and a change is seen within 2 s of the window having focus, which is when the user looks. |
| 7 | FNV-1a as the fingerprint. | Yes: it tells a changed file from an unchanged one, which is all it is for, and it is already in the tree. |
| 8 | Rough clears each level through DreamCarve's Pocket code, split to cut one level at a time (slice 9). | Yes (the maintainer, 2026-12-01). `dc_cam::pocket` is itself the port of the PureCutCNC code upstream's rough calls (`pocket.ts`, `pocketPatterns.ts`) and matches it in the Pocket goldens, so rough parity is held as those are: each level's rings as sets and its links by length, within 0.01 mm. The alternatives were a second copy of the clearing for rough alone, which would drift from Pocket's; running one hidden Pocket operation a level, which retracts and re-enters where a link would do; and roughing straight off the height grid, which has no upstream and no Offset strategy. **Parity as held (the maintainer, 2026-12-02):** DreamCarve's rings keep round corners, the true offset of the model, and no mitred kernel is built; the fixtures are compared in millimetres; levels exactly, wall rings' straight runs within 0.01 mm with corners left out, a ring in a recess within 0.02 mm. Rings inside the block's envelope are within 0.8 mm; what is held at 0.01 mm there is what each program clears, away from corners (`surface_block_rough_coverage`: PureCutCNC alone clears the tips of the envelope's four corners, 13.6 mm² a level and 1.08 mm deep; DreamCarve alone 0.9 mm² beside the model's corners, and on the five levels above the plate 1.9 mm² beside the boss, up to 0.32 mm outside any corner's neighbourhood, where PureCutCNC's ring leaves the boss's offset; DreamCarve's cuts are never nearer the model than the radius and the leave). |
| 9 | `surface_finish_outside_rough` reads two operations, which no warning has done. | It is raised by `dc_job::build`, where every operation is in hand, and is a warning only. |
| 10 | The Model layer shows the model in place of the stock, not over it. | In place: one height texture, no blending. Functional 133 is amended to say so. **Superseded 2026-12-06:** the model is its own triangles, drawn with the stock against one depth buffer ("Seeing a model"); there is still no blending but Stock opacity's veil. |
| 11 | `tiff` is the one new dependency. | Taken, decode only, and it reads 32-bit float (the maintainer, 2026-12-01): elevation and depth data is usually published as float GeoTIFF, so a reader of 8 and 16 bits alone would carry the dependency and still refuse the files that are the reason for it. |
| 12 | SolidCraft as a second upstream, beside PureCutCNC, for the three file readers. | Yes (the maintainer, 2026-12-01), as a reference to port from and never a dependency; SolidCore not at all in this phase. `AGENTS.md` and `NOTICE` gain their lines in slice 3. |
