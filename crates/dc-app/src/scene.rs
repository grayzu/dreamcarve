// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Scene (`docs/specs/phase-4/design.md`, "Data model → dc-app"): the
//! read model the Viewport draws and [`pick`](crate::viewport::pick) reads.
//! Every visible instance's outlines in project space, placed by the
//! instance's transform exactly as the generators and the preview place
//! them (`Transform::apply_polyline`), each placed tab's project-space
//! point with the enabled Profiles that cross it (none draws it hollow,
//! slice 17), and each enabled operation's generation state. The app rebuilds
//! it when the snapshot or a generation result changes, never per frame,
//! so selecting, panning and zooming cost nothing here.
//!
//! Each enabled operation carries the runs of its stored result (slice
//! 16): the generator's toolpaths as they came back from the worker, the
//! marks [`dc_job::preview::marks`] finds in each (the ones `--preview`
//! draws, acceptance 79), and the operation's colour, which every run of
//! it draws in ([`crate::operations::colour_at`]: one colour per
//! operation, its row's). A stale operation that waits for its new result
//! keeps its last result's runs, which the Viewport draws faded, until
//! the new one lands (acceptance 87); one that cannot generate, because
//! validation refuses the project, holds none, so nothing that is not
//! what the project cuts is drawn as a toolpath (capability 71: "the
//! operation draws nothing"). The runs are shared, not copied, between
//! Scenes while their result stands.
//!
//! [`strokes`] reads a toolpath as the Viewport draws it: one stroke per
//! move, a rapid, a cut or a plunge, with arcs kept; display code
//! flattens and coalesces them (`dreamcarve-app::viewport::lod`), never
//! the toolpath itself.
//!
//! With an enabled Inlay the Scene holds its male board (slice 14, #543;
//! [`MaleBoardView`]): the board's frame, its origin mark and the Inlay's
//! design mirrored as the generator mirrors it
//! ([`dc_job::preview::male_shapes`]) with its drawn boundary, when it has
//! one ([`dc_job::preview::male_boundaries`]), all offset to the right of the
//! stock by one stock width plus [`MALE_BOARD_GAP_MM`] for display only.
//! The male runs stay in their board's own space, as `--preview` and the
//! export read them; the Viewport adds [`Scene::board_offset`] as it
//! draws them.
//!
//! While an operation is selected, hovered in the list or having its
//! targets edited, the Scene holds its target marks (slice 27, #619;
//! capability 67; [`TargetMarks`]): which shapes draw as targets, in
//! which colour, and that the rest fade. They are view state, set by the
//! app when that operation or its targets change and never per frame;
//! [`Scene::targets_revision`] tells the renderer when to redraw the
//! shapes for them.
//!
//! Every visible bitmap is in the Scene too (slice 6, #535; capability
//! 56; [`SceneBitmap`]): its footprint in project space and its pixels,
//! for the Viewport to draw as a textured quad under the shapes. The
//! pixels are decoded when a bitmap's stored picture changes and shared
//! between Scenes while it stands, so an edit elsewhere decodes nothing.

//!
//! Every instance of a model is in the Scene as well (phase 7 functional
//! spec, capabilities 131 and 133; [`SceneModel`]): the model it places,
//! how it places it, and the model's own box, read once for a model's
//! geometry and kept between Scenes by [`dc_project::Model::key`]. The
//! Viewport draws the model's picture from it under the instance's
//! transform, and Properties reads its size, its Top and its Bottom from
//! it without reading a mesh in a frame. The model's outline is the
//! instance's shape, like any other, so it is picked, snapped to and
//! measured as one.
//!
//! In a two-sided project the Scene is of the side shown
//! (`docs/specs/phase-7/two-sided-design.md`, "Visual design"; functional
//! capabilities 156 and 160; [`Scene::face`]): that side's operations and
//! Profile tabs alone, and each model's picture seen from that side
//! ([`SceneModel::picture`]). Everything in it is still in project space,
//! the top side's: the Viewport's camera draws it mirrored for the bottom
//! side ([`crate::Camera::turned`]), so a shape is one thing, picked,
//! moved and edited where the project has it, whichever side is shown. A
//! bottom-side run is generated in the bottom side's own frame, the stock
//! turned over, so the Scene holds it brought back in plan
//! (`dc_job::sides::to_project`, each move's Z left as it is cut, down
//! from the face that is up, which the depth colours and the marks
//! read): drawn through the mirrored camera it lies where the machine
//! cuts it. A bottom-side Inlay's male board, which is never turned
//! over, is placed so that the same camera draws it unmirrored.

use std::sync::Arc;

use dc_geometry::{
    EPS_MM, Point, Point3, Polyline, Rect, Segment, Transform, Vec2, point_segment_distance_mm,
};
use dc_job::model::{LocalBox, Placement};
use dc_job::preview::{self, Marks};
use dc_job::{EmitOp, MoveKind, RunLabel, Toolpath};
use dc_project::{
    Bitmap, BitmapId, Board, DefinitionId, Face, Grayscale, InstanceId, Model, Operation,
    OperationId, Project, Shape as DrawnShape, TabId, Turn,
};

use crate::generation::{Fnv, Generation, SnapshotId};

/// The tolerance the Scene flattens outlines to for picking and the
/// marquee, mm: well under a pixel at any zoom a click is aimed at.
pub const PICK_FLATTEN_MM: f64 = 0.01;

/// One visible instance, placed.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// The instance.
    pub instance: InstanceId,
    /// Its name, for the status bar's hover readout.
    pub name: String,
    /// Locked: drawn grey with a padlock, picked but not transformed.
    pub locked: bool,
    /// Construction geometry (phase 5, capability 100): drawn dashed in
    /// its own colour, snapped to, never cut.
    pub construction: bool,
    /// The definition it places, which a geometry edit writes.
    pub definition: DefinitionId,
    /// Where the origin of a parametric shape's own space is placed, mm:
    /// the centre of a rectangle, circle, ellipse, polygon, slot or gear,
    /// which the Centre snap offers (capability 82). `None` for a path,
    /// a text and a plain outline, whose origin is no centre.
    pub centre: Option<Point>,
    /// Its definition's profiles in project space, mm, arcs kept.
    pub outlines: Vec<Polyline>,
    /// `outlines` with every arc flattened to [`PICK_FLATTEN_MM`].
    pub flat: Vec<Polyline>,
    /// The outlines' bounding box, mm; `None` when they have no vertex.
    pub bounds: Option<Rect>,
}

/// One visible bitmap, as the Viewport draws it under the shapes
/// (capability 56): a textured quad over its footprint.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneBitmap {
    /// The bitmap.
    pub id: BitmapId,
    /// Its name, for the status bar's hover readout.
    pub name: String,
    /// Locked, as its row's padlock shows.
    pub locked: bool,
    /// How strongly it is drawn, 0.1 to 1 (phase 5, capability 101).
    pub opacity_fraction: f64,
    /// Its footprint in project space, mm, Y-up: `min` is the bottom-left
    /// corner, `max` the top-right.
    pub footprint: Rect,
    /// The picture's width, pixels.
    pub width_px: u32,
    /// The picture's height, pixels.
    pub height_px: u32,
    /// The picture: 8-bit gray, 0 black to 255 white, row-major from the
    /// **top** row, so row 0 lies along `footprint.max.y` and the last row
    /// along `footprint.min.y`; the renderer's world-to-screen flip is the
    /// only one. `None` when the stored picture cannot be decoded, which
    /// validation reports; the footprint is still drawn.
    pub pixels: Option<Arc<Grayscale>>,
    /// A key of the stored picture (a hash of its text): it changes when
    /// the picture does and on nothing else, so the renderer uploads a
    /// texture once per key. Moving, renaming or locking the bitmap keeps
    /// it.
    pub picture: u64,
}

/// The visible bitmaps of `project`, in file order, the pixels of
/// `previous` kept where the stored picture is the same.
fn bitmaps(project: &Project, previous: &[SceneBitmap]) -> Vec<SceneBitmap> {
    project
        .bitmaps
        .iter()
        .filter(|b| b.visible)
        .map(|bitmap| {
            let picture = picture_key(bitmap);
            let kept = previous
                .iter()
                .find(|p| p.id == bitmap.id && p.picture == picture)
                .and_then(|p| p.pixels.as_ref());
            SceneBitmap {
                id: bitmap.id.clone(),
                name: bitmap.name.clone(),
                locked: bitmap.locked,
                opacity_fraction: bitmap.opacity_fraction,
                footprint: Rect {
                    min: Point::new(bitmap.x_mm, bitmap.y_mm),
                    max: Point::new(
                        bitmap.x_mm + bitmap.width_mm,
                        bitmap.y_mm + bitmap.height_mm,
                    ),
                },
                width_px: bitmap.width_px,
                height_px: bitmap.height_px,
                pixels: kept
                    .map(Arc::clone)
                    .or_else(|| bitmap.pixels().ok().map(Arc::new)),
                picture,
            }
        })
        .collect()
}

/// The key of `bitmap`'s stored picture: its pixel size and its PNG's
/// text, hashed.
fn picture_key(bitmap: &Bitmap) -> u64 {
    let mut hash = Fnv::new();
    hash.bytes(&bitmap.width_px.to_le_bytes());
    hash.bytes(&bitmap.height_px.to_le_bytes());
    hash.bytes(bitmap.png_base64.as_bytes());
    hash.0
}

/// One instance of a model (phase 7, capabilities 131 and 133): what
/// the Viewport draws its picture from, and what Properties reads.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneModel {
    /// The instance.
    pub instance: InstanceId,
    /// Whether it is shown: a hidden one is still here, for Properties.
    pub visible: bool,
    /// Whether it is locked.
    pub locked: bool,
    /// The model it places. Its geometry is shared with the project's,
    /// not copied.
    pub model: Model,
    /// [`Model::key`] of it: what its triangles are kept by.
    pub key: u64,
    /// The model as the 2D Viewport pictures it: the model itself on the
    /// top side, and on the bottom side of a two-sided project the model
    /// seen from below ([`Model::seen_from`]), its underside up. Placed
    /// by `transform` like the model, and mirrored with everything else
    /// by the camera, it is the turned model's view from above.
    pub picture: Model,
    /// [`Model::key`] of `picture`: what a picture of the model is kept
    /// by. `key` itself on the top side.
    pub picture_key: u64,
    /// How the instance places the model in plan.
    pub transform: Transform,
    /// The model's own box in definition space.
    pub local: LocalBox,
    /// Its size, scale, Top and Bottom as placed.
    pub placement: Placement,
}

/// The instances of models in `project`, in file order, the boxes of
/// `previous` kept where the model is the same, so a mesh is read once
/// for a model and not once for a snapshot.
fn models(project: &Project, previous: &[SceneModel], face: Face) -> Vec<SceneModel> {
    project
        .instances
        .iter()
        .filter_map(|instance| {
            let id = project
                .definitions
                .get(&instance.definition)?
                .model
                .as_ref()?;
            let model = project.models.iter().find(|model| model.id == *id)?;
            let key = model.key();
            let local = previous
                .iter()
                .find(|kept| kept.key == key)
                .map(|kept| kept.local)
                .or_else(|| dc_job::model::local_box(model).ok())?;
            let placement = dc_job::model::placement_with(project, &instance.id, local).ok()?;
            let picture = match face {
                Face::Top => model.clone(),
                // As `Project::turned` turns it: seen from the other face.
                Face::Bottom => Model {
                    seen_from: model.seen_from.other(),
                    ..model.clone()
                },
            };
            Some(SceneModel {
                instance: instance.id.clone(),
                visible: instance.visible,
                locked: instance.locked,
                model: model.clone(),
                key,
                picture_key: picture.key(),
                picture,
                transform: instance.transform,
                local,
                placement,
            })
        })
        .collect()
}

/// The gap between the stock's right edge and the male board's left edge
/// on the Viewport, mm (`docs/specs/phase-4/design.md`, "Data model →
/// dc-app": "one stock-width plus 20 mm"). Display only.
pub const MALE_BOARD_GAP_MM: f64 = 20.0;

/// One Inlay's design on the male board, as its male cuts it: not an
/// instance, and never selected as one (capability 72); a click on it
/// selects the Inlay.
#[derive(Debug, Clone, PartialEq)]
pub struct MaleShape {
    /// The Inlay.
    pub op: OperationId,
    /// Its targets' closed outlines, mirrored as the generator mirrors
    /// them and offset onto the drawn male board, mm, arcs kept.
    pub outlines: Vec<Polyline>,
    /// `outlines` with every arc flattened to [`PICK_FLATTEN_MM`].
    pub flat: Vec<Polyline>,
    /// The outlines' bounding box, mm; `None` when they have no vertex.
    pub bounds: Option<Rect>,
}

/// The male inlay board as the Viewport draws it (capability 72;
/// `experience.md`, section 9, "Male inlay board"), in display
/// coordinates: project millimetres moved right by [`MaleBoardView::offset`].
#[derive(Debug, Clone, PartialEq)]
pub struct MaleBoardView {
    /// The Inlay whose board it is: the first enabled one that cuts its
    /// male, else the first enabled one.
    pub op: OperationId,
    /// Its name, for the status bar's hover readout.
    pub name: String,
    /// Where the board is drawn relative to where it is cut: one stock
    /// width plus [`MALE_BOARD_GAP_MM`] to the right, mm.
    pub offset: Vec2,
    /// The board's outline, offset, mm.
    pub frame: Rect,
    /// Its origin mark: the origin preset's point on the board, offset.
    pub origin_mm: Point,
    /// Each Inlay's design as its male cuts it, offset; none while no
    /// Inlay's male board thickness is set (the male board is empty).
    pub shapes: Vec<MaleShape>,
    /// Each Inlay's drawn boundary as its male cuts it
    /// ([`dc_job::preview::male_boundaries`]: the shapes its `boundary`
    /// lists, mirrored with the design), offset: the band's outer edge,
    /// drawn dashed as `--preview` draws it. None for a band grown from
    /// the design by the margin, and while the male is not cut.
    pub boundaries: Vec<Polyline>,
}

/// The male board of the side shown: that of the side's view, and for
/// the bottom side every point of it at its mirror image
/// ([`Turn::plan`]), so the camera that draws the turned stock mirrored
/// draws the board, which is never turned over, as it lies: to the right
/// of the stock, its design as its male cuts it.
fn male_board_on(view: &Project, turn: Option<&Turn>) -> Option<MaleBoardView> {
    let board = male_board(view)?;
    let Some(turn) = turn else {
        return Some(board);
    };
    let plan = turn.plan();
    let at = |p: Point| plan.apply(p);
    let (a, b) = (at(board.frame.min), at(board.frame.max));
    let outlines = |outlines: &[Polyline]| -> Vec<Polyline> {
        outlines
            .iter()
            .filter_map(|o| plan.apply_polyline(o).ok())
            .collect()
    };
    let shapes = board
        .shapes
        .iter()
        .map(|shape| {
            let outlines = outlines(&shape.outlines);
            let flat = outlines
                .iter()
                .map(|o| o.with_arcs_flattened(PICK_FLATTEN_MM))
                .collect();
            let bounds = outlines
                .iter()
                .filter_map(Polyline::bounds)
                .fold(None, |acc, b| Some(join(acc, b)));
            MaleShape {
                op: shape.op.clone(),
                outlines,
                flat,
                bounds,
            }
        })
        .collect();
    // The mirror of the offset, as a direction: a run brought back by
    // the turn's plan lands on the board when moved by it.
    let origin = at(Point::new(0.0, 0.0));
    let moved = at(Point::new(board.offset.x, board.offset.y));
    Some(MaleBoardView {
        offset: Vec2::new(moved.x - origin.x, moved.y - origin.y),
        frame: Rect {
            min: Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: Point::new(a.x.max(b.x), a.y.max(b.y)),
        },
        origin_mm: at(board.origin_mm),
        shapes,
        boundaries: outlines(&board.boundaries),
        ..board
    })
}

/// The male board of `project`, when it has an enabled Inlay.
fn male_board(project: &Project) -> Option<MaleBoardView> {
    let (inlay, stock) = project.male_board().map_or_else(
        || {
            project.operations.iter().find_map(|op| match op {
                Operation::Inlay(inlay) if inlay.enabled => {
                    Some((inlay, inlay.male_board.stock(&project.stock)))
                }
                _ => None,
            })
        },
        Some,
    )?;
    let offset = Vec2::new(project.stock.width_mm + MALE_BOARD_GAP_MM, 0.0);
    let shift = Transform::translate(offset.x, offset.y);
    let frame = Rect {
        min: shift.apply(Point::new(0.0, 0.0)),
        max: shift.apply(Point::new(stock.width_mm, stock.height_mm)),
    };
    let shapes = preview::male_shapes(project)
        .into_iter()
        .map(|design| {
            let outlines: Vec<Polyline> = design
                .outlines
                .iter()
                .filter_map(|o| shift.apply_polyline(o).ok())
                .collect();
            let flat = outlines
                .iter()
                .map(|o| o.with_arcs_flattened(PICK_FLATTEN_MM))
                .collect();
            let bounds = outlines
                .iter()
                .filter_map(Polyline::bounds)
                .fold(None, |acc, b| Some(join(acc, b)));
            MaleShape {
                op: design.op,
                outlines,
                flat,
                bounds,
            }
        })
        .collect();
    let boundaries = preview::male_boundaries(project)
        .iter()
        .flat_map(|boundary| &boundary.outlines)
        .filter_map(|outline| shift.apply_polyline(outline).ok())
        .collect();
    Some(MaleBoardView {
        op: inlay.id.clone(),
        name: inlay.name.clone(),
        offset,
        frame,
        origin_mm: shift.apply(project.origin.xy.point_mm(&stock)),
        shapes,
        boundaries,
    })
}

/// A placed tab, in project space.
#[derive(Debug, Clone, PartialEq)]
pub struct TabMark {
    /// The tab.
    pub id: TabId,
    /// Its centre placed by its instance's transform, mm.
    pub at_mm: Point,
    /// The instance whose outline holds it.
    pub instance: InstanceId,
    /// Its width along the outline, mm.
    pub width_mm: f64,
    /// The outline's direction at the point of it nearest the tab, a unit
    /// vector in project space: the tab's span runs along it.
    pub tangent: Vec2,
    /// The enabled Profiles that cross it, in operation order
    /// (`dc_job::tabs::crossed_by`, slice 17); for a model's tab, the
    /// enabled surface operations of either side that cut round its
    /// model (`viewport::tabs::cut_round`). Empty draws it hollow.
    pub crossed_by: Vec<OperationId>,
    /// A model's tab's thickness, mm (two-sided functional spec,
    /// capability 163); `None` for a Profile's tab.
    pub thickness_mm: Option<f64>,
    /// For a model's tab, the unit direction square to the outline that
    /// points off the model: the tab is drawn across the cut round the
    /// model, along it. For a Profile's tab, the outline's right.
    pub outward: Vec2,
}

impl TabMark {
    /// Whether no enabled Profile crosses it: the Viewport draws it hollow.
    #[must_use]
    pub fn hollow(&self) -> bool {
        self.crossed_by.is_empty()
    }
}

/// One tool run of an operation, as the Viewport draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneRun {
    /// The run as generated: operation, tool, toolpath, board.
    pub run: EmitOp,
    /// Its tab marks, start points and holes, as `--preview` draws them.
    pub marks: Marks,
}

impl SceneRun {
    /// Whether it is a clearing pass of a carve: drawn in the operation's
    /// colour, lighter than the V-bit's lines (capability 70).
    #[must_use]
    pub const fn is_clearing(&self) -> bool {
        matches!(self.run.label, RunLabel::Clearing(_))
    }
}

/// An enabled operation's generation state and its last result's runs.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneOperation {
    /// The operation.
    pub id: OperationId,
    /// Its name, for the depth legend.
    pub name: String,
    /// Its position in the project's list.
    pub index: usize,
    /// Whether its stored result is not the current snapshot's (or it has
    /// none yet): its runs, when it has any, are drawn faded until the
    /// new one lands.
    pub stale: bool,
    /// The palette index of its colour
    /// ([`crate::operations::colour_at`] its place in the project's
    /// list, repeating after eight): its row's, and every run of it
    /// draws in it, a clearing pass lighter ([`SceneRun::is_clearing`]),
    /// on the stock and on the male board. It does not depend on the
    /// other operations' runs or on whether they are ticked, where
    /// `--preview` counts a colour per run (`dc_job::preview::render`).
    pub colour: usize,
    /// Its stored result's runs, in cut order; empty before the first
    /// result, after a generation error, and while it is stale with no
    /// result coming ([`Generation::is_blocked`]).
    pub runs: Arc<[SceneRun]>,
    /// Its runs' cutting moves as clicks pick them (#576), built with
    /// `runs` and shared with them.
    pub cuts: Arc<CutIndex>,
    /// Which result `runs` are: its snapshot and digest.
    result: Option<(SnapshotId, u64)>,
}

impl SceneOperation {
    /// Which result its runs are, as a cache key: it changes when a new
    /// result replaces them, and on nothing else.
    #[must_use]
    pub fn result_key(&self) -> Option<(SnapshotId, u64)> {
        self.result
    }
}

/// How a shape draws while an operation's targets are marked (capability
/// 67; `experience.md`, section 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeStyle {
    /// No operation is marked: the shape's own look.
    Normal,
    /// A target of the marked operation: its outline 2 px in the
    /// operation's colour.
    Target {
        /// The operation's place in the preview's palette
        /// ([`TargetMarks::colour`]).
        colour: usize,
    },
    /// Not a target of the marked operation: drawn at 40 %.
    Faded,
}

/// The targets the Viewport and the Design Tree mark (capability 67): the
/// selected operation's, a hovered row's as a preview, or the draft of a
/// target edit, which follows each click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetMarks {
    /// The operation whose targets they are.
    pub op: OperationId,
    /// The palette index of its colour
    /// ([`crate::operations::colour_at`]): its row's and its toolpath's
    /// ([`SceneOperation::colour`]).
    pub colour: usize,
    /// The marked instances, in the record's or the draft's order.
    pub targets: Vec<InstanceId>,
    /// The picture a marked Photo V-Carve carves (slice 15, #544): its
    /// target, where every other kind's are shapes. It may name a bitmap
    /// the project no longer has. `None` for any other kind.
    pub picture: Option<BitmapId>,
}

/// What the Viewport shows of one snapshot.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    revision: u64,
    shapes_revision: u64,
    targets: Option<TargetMarks>,
    targets_revision: u64,
    shapes: Vec<Shape>,
    bitmaps: Vec<SceneBitmap>,
    models: Vec<SceneModel>,
    tabs: Vec<TabMark>,
    operations: Vec<SceneOperation>,
    bounds: Option<Rect>,
    male_board: Option<MaleBoardView>,
    /// The side shown ([`Scene::face`]).
    face: Face,
    /// The turn the bottom side's runs were brought back by; `None` on
    /// the top side.
    turn: Option<Turn>,
}

/// How many lines one chunk of a [`CutIndex`] holds: consecutive moves
/// lie close together, so a chunk's box is small and most chunks are
/// passed over by their box alone.
const CHUNK_LINES: usize = 64;

/// One run of consecutive cutting lines and the box around them.
#[derive(Debug, Clone, PartialEq)]
struct CutChunk {
    bounds: Rect,
    lines: Vec<(Point, Point)>,
}

/// An operation's cutting moves on the female board as a click picks them
/// (#576): every cut the Viewport draws, arcs flattened to
/// [`PICK_FLATTEN_MM`], in chunks of consecutive lines with their boxes.
/// Built once per result, when the Scene takes its runs, so a hover or a
/// click only measures the chunks whose box it falls near.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CutIndex {
    chunks: Vec<CutChunk>,
}

impl CutIndex {
    /// The index of `runs`' cutting moves. The male board's runs are left
    /// out: they are drawn moved onto the male board, where a click picks
    /// the board's shape and so the Inlay (`Hit::MaleBoardShape`, #543).
    #[must_use]
    pub fn of(runs: &[SceneRun]) -> Self {
        let mut lines: Vec<(Point, Point)> = Vec::new();
        for run in runs
            .iter()
            .filter(|r| r.run.board != dc_project::Board::Male)
        {
            for stroke in strokes(&run.run.toolpath) {
                if stroke.kind != StrokeKind::Cut {
                    continue;
                }
                let points = stroke.points(PICK_FLATTEN_MM);
                for pair in points.windows(2) {
                    if let [a, b] = pair
                        && xy(*a).distance_to(xy(*b)) > XY_EPS_MM
                    {
                        lines.push((xy(*a), xy(*b)));
                    }
                }
            }
        }
        let chunks = lines
            .chunks(CHUNK_LINES)
            .filter_map(|chunk| {
                let (first, _) = chunk.first()?;
                let bounds = chunk.iter().fold(
                    Rect {
                        min: *first,
                        max: *first,
                    },
                    |b, (a, c)| b.including(*a).including(*c),
                );
                Some(CutChunk {
                    bounds,
                    lines: chunk.to_vec(),
                })
            })
            .collect();
        Self { chunks }
    }

    /// Whether it holds no cut.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// The distance from `p` to the nearest cut, mm, when one is within
    /// `within_mm`.
    #[must_use]
    pub fn distance_mm(&self, p: Point, within_mm: f64) -> Option<f64> {
        self.chunks
            .iter()
            .filter(|c| {
                p.x >= c.bounds.min.x - within_mm
                    && p.x <= c.bounds.max.x + within_mm
                    && p.y >= c.bounds.min.y - within_mm
                    && p.y <= c.bounds.max.y + within_mm
            })
            .flat_map(|c| c.lines.iter())
            .map(|(start, end)| {
                point_segment_distance_mm(
                    Segment {
                        start: *start,
                        end: *end,
                        bulge: 0.0,
                    },
                    p,
                )
            })
            .filter(|d| *d <= within_mm)
            .reduce(f64::min)
    }
}

/// `run`, made in the bottom side's frame, as project space has it in
/// plan (`dc_job::sides::to_project`: every point at its mirror image,
/// each arc's sense swapped), each move's Z left as it is cut. A male
/// board's run is mapped the same way: [`male_board_on`] places its
/// board to match.
fn brought_back(turn: &Turn, run: &EmitOp) -> EmitOp {
    let mut toolpath = dc_job::sides::to_project(turn, &run.toolpath);
    for (mv, cut) in toolpath.moves.iter_mut().zip(&run.toolpath.moves) {
        mv.to.z = cut.to.z;
    }
    EmitOp {
        toolpath,
        // The emitter's hole records are in the side's frame, and
        // nothing drawn reads them.
        holes: None,
        ..run.clone()
    }
}

/// Each enabled operation of the side shown (every one, with one side)
/// with `generation`'s state and its
/// stored runs, those of `previous` reused where their result stands. An
/// operation that is stale with no result coming takes none of its
/// stored runs: they are not what the project cuts, and nothing will
/// replace them until the project validates again. With `turn`, the
/// bottom side's, each run is [`brought_back`] and its marks are read
/// from it so; `previous` must then have been brought back by the same
/// turn.
fn operations(
    project: &Project,
    generation: &Generation,
    previous: &[SceneOperation],
    (face, turn): (Face, Option<&Turn>),
) -> Vec<SceneOperation> {
    let two_sided = project.stock.sides.is_two();
    project
        .operations
        .iter()
        .enumerate()
        .filter(|(_, op)| op.enabled() && (!two_sided || op.face() == face))
        .map(|(index, op)| {
            let stored = generation
                .result(op.id())
                .filter(|_| !generation.is_blocked(op.id()));
            let result = stored.map(|r| (r.snapshot, r.digest));
            let kept = previous
                .iter()
                .find(|p| p.id == *op.id() && p.result == result && result.is_some());
            let (runs, cuts): (Arc<[SceneRun]>, Arc<CutIndex>) = match (kept, stored) {
                (Some(kept), _) => (Arc::clone(&kept.runs), Arc::clone(&kept.cuts)),
                (None, Some(stored)) => {
                    let runs: Arc<[SceneRun]> =
                        stored
                            .runs
                            .iter()
                            .enumerate()
                            .map(|(k, run)| match turn {
                                Some(turn) => {
                                    let run = brought_back(turn, run);
                                    SceneRun {
                                        marks: preview::marks(&preview::Run::from(&run)),
                                        run,
                                    }
                                }
                                None => SceneRun {
                                    marks: stored.marks.get(k).cloned().unwrap_or_else(|| {
                                        preview::marks(&preview::Run::from(run))
                                    }),
                                    run: run.clone(),
                                },
                            })
                            .collect();
                    let cuts = Arc::new(CutIndex::of(&runs));
                    (runs, cuts)
                }
                (None, None) => (Arc::from(Vec::new()), Arc::default()),
            };
            SceneOperation {
                id: op.id().clone(),
                name: op.name().to_owned(),
                index,
                stale: !generation.is_current(op.id()),
                colour: crate::operations::colour_at(index),
                runs,
                cuts,
                result,
            }
        })
        .collect()
}

/// Every placed tab of the side shown whose instance `project` has,
/// placed, with the outline's direction at it and the enabled Profiles
/// that cross it: those of `view`, the side's own view, which holds that
/// side's Profiles and tabs alone (with one side, the project itself).
/// Then, in a two-sided project, every model tab, on both sides: it
/// belongs to its model, which both sides cut round (capability 163).
fn tab_marks(project: &Project, view: &Project, face: Face) -> Vec<TabMark> {
    let two_sided = project.stock.sides.is_two();
    let mut crossings = crate::viewport::tabs::crossings(view);
    let mut marks: Vec<TabMark> = project
        .tabs
        .iter()
        .filter(|tab| !two_sided || tab.face == face)
        .filter_map(|tab| {
            let (at_mm, tangent) = crate::viewport::tabs::tab_frame(project, tab)?;
            Some(TabMark {
                id: tab.id.clone(),
                at_mm,
                instance: tab.instance.clone(),
                width_mm: tab.width_mm,
                tangent,
                crossed_by: crossings.remove(&tab.id).unwrap_or_default(),
                thickness_mm: None,
                outward: Vec2::new(tangent.y, -tangent.x),
            })
        })
        .collect();
    if two_sided {
        marks.extend(project.model_tabs.iter().filter_map(|tab| {
            let (at_mm, tangent, outward) = crate::viewport::tabs::model_tab_frame(project, tab)?;
            Some(TabMark {
                id: tab.id.clone(),
                at_mm,
                instance: tab.instance.clone(),
                width_mm: tab.width_mm,
                tangent,
                crossed_by: crate::viewport::tabs::cut_round(project, &tab.instance),
                thickness_mm: Some(tab.thickness_mm),
                outward,
            })
        }));
    }
    marks
}

/// The joint box of `a` and `b`.
fn join(a: Option<Rect>, b: Rect) -> Rect {
    a.map_or(b, |a| a.including(b.min).including(b.max))
}

impl Scene {
    /// The Scene of `project` with `generation`'s state, numbered
    /// `revision`. An instance whose definition is missing or whose
    /// transform cannot place a profile is left out (validation reports
    /// it); a hidden one is left out (capability 72: "hidden absent").
    #[must_use]
    pub fn build(project: &Project, generation: &Generation, revision: u64) -> Self {
        Self::build_on(project, generation, revision, Face::Top)
    }

    /// [`Scene::build`] of the side `face` of a two-sided project
    /// (module docs): that side's operations and Profile tabs, its
    /// models pictured from that side, a bottom side's runs brought back
    /// to project space in plan. With one side `face` is not read: the
    /// Scene is the top's, as it always was.
    #[must_use]
    pub fn build_on(project: &Project, generation: &Generation, revision: u64, face: Face) -> Self {
        Self::rebuild(project, generation, revision, &Self::default(), face)
    }

    /// [`Scene::build`] for a new snapshot, the runs of `previous` kept
    /// where their result stands, so an edit does not copy every
    /// operation's toolpaths again.
    pub(crate) fn rebuild(
        project: &Project,
        generation: &Generation,
        revision: u64,
        previous: &Self,
        face: Face,
    ) -> Self {
        let face = if project.stock.sides.is_two() {
            face
        } else {
            Face::Top
        };
        // A stock that cannot be turned over (validation says why) has
        // no bottom view: its bottom side is drawn unmapped.
        let turn = (face == Face::Bottom)
            .then(|| Turn::of(project).ok())
            .flatten();
        let own = dc_job::sides::view(project, face);
        let view: &Project = own.as_deref().unwrap_or(project);
        let mut shapes = Vec::with_capacity(project.instances.len());
        let mut bounds = None;
        for instance in project.instances.iter().filter(|i| i.visible) {
            let Some(definition) = project.definitions.get(&instance.definition) else {
                continue;
            };
            let Ok(outlines) = definition
                .profiles
                .iter()
                .map(|p| instance.transform.apply_polyline(p))
                .collect::<Result<Vec<_>, _>>()
            else {
                continue;
            };
            let flat = outlines
                .iter()
                .map(|o| o.with_arcs_flattened(PICK_FLATTEN_MM))
                .collect();
            let shape_bounds = outlines
                .iter()
                .filter_map(Polyline::bounds)
                .fold(None, |acc, b| Some(join(acc, b)));
            if let Some(b) = shape_bounds {
                bounds = Some(join(bounds, b));
            }
            let centred = matches!(
                definition.shape,
                Some(
                    DrawnShape::Rectangle { .. }
                        | DrawnShape::Circle { .. }
                        | DrawnShape::Ellipse { .. }
                        | DrawnShape::Polygon { .. }
                        | DrawnShape::Slot { .. }
                        | DrawnShape::Gear { .. }
                )
            );
            shapes.push(Shape {
                instance: instance.id.clone(),
                name: instance.name.clone(),
                locked: instance.locked,
                construction: instance.construction,
                definition: instance.definition.clone(),
                centre: centred.then(|| instance.transform.apply(Point::new(0.0, 0.0))),
                outlines,
                flat,
                bounds: shape_bounds,
            });
        }
        let tabs = tab_marks(project, view, face);
        // Runs brought back by another turn, or by none, are not these.
        let kept: &[SceneOperation] = if previous.turn == turn {
            &previous.operations
        } else {
            &[]
        };
        Self {
            revision,
            shapes_revision: revision,
            // The marks are the app's to set; a rebuild keeps them.
            targets: previous.targets.clone(),
            targets_revision: previous.targets_revision,
            shapes,
            bitmaps: bitmaps(project, &previous.bitmaps),
            models: models(project, &previous.models, face),
            tabs,
            operations: operations(project, generation, kept, (face, turn.as_ref())),
            bounds,
            male_board: male_board_on(view, turn.as_ref()),
            face,
            turn,
        }
    }

    /// The Scene after a generation result, Stop or Regenerate all on the
    /// same snapshot: the operations' state re-read and the runs of a
    /// result that stands kept, the shapes kept (on
    /// 500 shapes, placing every outline again would cost a frame), under
    /// `revision`.
    pub(crate) fn refresh_operations(
        &mut self,
        project: &Project,
        generation: &Generation,
        revision: u64,
    ) {
        self.operations = operations(
            project,
            generation,
            &self.operations,
            (self.face, self.turn.as_ref()),
        );
        self.revision = revision;
    }

    /// The side shown: the top, but in a two-sided project whose bottom
    /// side is being looked at ([`crate::App::face`]).
    #[must_use]
    pub fn face(&self) -> Face {
        self.face
    }

    /// The turn that takes project space to the frame of the side shown
    /// and back, on the bottom side; `None` on the top side. A point of
    /// the Scene through [`Turn::point`] is where the machine has it
    /// with that side up, which is what the read-out shows.
    #[must_use]
    pub fn turn(&self) -> Option<&Turn> {
        self.turn.as_ref()
    }

    /// Which build this is: it changes on every rebuild and every result
    /// and on nothing else.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Which build of the shapes and tabs this is: it changes only when
    /// the snapshot does, so the renderer re-uploads the shape layers
    /// only then, not for every generation result.
    #[must_use]
    pub fn shapes_revision(&self) -> u64 {
        self.shapes_revision
    }

    /// Marks `targets`, or nothing: the revision moves only when they
    /// differ from what is marked.
    pub(crate) fn mark_targets(&mut self, targets: Option<TargetMarks>) {
        if self.targets != targets {
            self.targets = targets;
            self.targets_revision = self.targets_revision.wrapping_add(1);
        }
    }

    /// The marked operation's targets, while one is marked.
    #[must_use]
    pub fn targets(&self) -> Option<&TargetMarks> {
        self.targets.as_ref()
    }

    /// Which marks these are: it changes when the marked operation, its
    /// colour or its targets do, and on nothing else, so the renderer
    /// redraws the shapes for a change of marks and not per frame.
    #[must_use]
    pub fn targets_revision(&self) -> u64 {
        self.targets_revision
    }

    /// How instance `id` draws: [`ShapeStyle::Normal`] with nothing
    /// marked, else a target or faded.
    #[must_use]
    pub fn style(&self, id: &InstanceId) -> ShapeStyle {
        match &self.targets {
            None => ShapeStyle::Normal,
            Some(marks) if marks.targets.contains(id) => ShapeStyle::Target {
                colour: marks.colour,
            },
            Some(_) => ShapeStyle::Faded,
        }
    }

    /// The visible instances in file order: the last is drawn on top.
    #[must_use]
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    /// The visible instance `id`, if it is in the Scene.
    #[must_use]
    pub fn shape(&self, id: &InstanceId) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.instance == *id)
    }

    /// The visible bitmaps in file order, drawn under the shapes
    /// (capability 56): the last is drawn on top of the others.
    #[must_use]
    pub fn bitmaps(&self) -> &[SceneBitmap] {
        &self.bitmaps
    }

    /// The visible bitmap `id`, if it is in the Scene.
    #[must_use]
    pub fn bitmap(&self, id: &BitmapId) -> Option<&SceneBitmap> {
        self.bitmaps.iter().find(|b| b.id == *id)
    }

    /// Every instance of a model, in file order, hidden ones too.
    #[must_use]
    pub fn models(&self) -> &[SceneModel] {
        &self.models
    }

    /// The model instance `id` places, if it places one.
    #[must_use]
    pub fn model(&self, id: &InstanceId) -> Option<&SceneModel> {
        self.models.iter().find(|m| m.instance == *id)
    }

    /// The placed tabs.
    #[must_use]
    pub fn tabs(&self) -> &[TabMark] {
        &self.tabs
    }

    /// The placed tab `id`, if it is in the Scene.
    #[must_use]
    pub fn tab(&self, id: &TabId) -> Option<&TabMark> {
        self.tabs.iter().find(|t| t.id == *id)
    }

    /// The enabled operations, in list order.
    #[must_use]
    pub fn operations(&self) -> &[SceneOperation] {
        &self.operations
    }

    /// The enabled operation `id`, if it is in the Scene.
    #[must_use]
    pub fn operation(&self, id: &OperationId) -> Option<&SceneOperation> {
        self.operations.iter().find(|o| o.id == *id)
    }

    /// Every stored run of every enabled operation, in list order: what
    /// `--preview` draws, once every operation is current.
    pub fn runs(&self) -> impl Iterator<Item = &EmitOp> {
        self.operations
            .iter()
            .flat_map(|o| o.runs.iter().map(|r| &r.run))
    }

    /// The stored runs that cut `board`, in list order: an Inlay's male
    /// runs on [`Board::Male`] (#498), every other run on the stock. The
    /// export dialog's per-board rows read them (slice 18).
    pub fn runs_on(&self, board: Board) -> impl Iterator<Item = &EmitOp> {
        self.runs().filter(move |r| r.board == board)
    }

    /// The male board, with an enabled Inlay (slice 14, #543).
    #[must_use]
    pub fn male_board(&self) -> Option<&MaleBoardView> {
        self.male_board.as_ref()
    }

    /// Where the Viewport draws the runs that cut `board`, relative to
    /// their project space, mm: nothing for the stock, the male board's
    /// offset for its runs; `None` when there is no male board to draw
    /// them on.
    #[must_use]
    pub fn board_offset(&self, board: Board) -> Option<Vec2> {
        match board {
            Board::Female => Some(Vec2::new(0.0, 0.0)),
            Board::Male => self.male_board.as_ref().map(|b| b.offset),
        }
    }

    /// The Viewport's SVG dump: `--preview`'s picture of the stored runs
    /// (`dc_job::preview::render`; acceptance 79). Equal to the CLI's file
    /// for the saved project once every operation is current.
    #[must_use]
    pub fn preview_svg(&self, project: &Project) -> String {
        let runs: Vec<preview::Run<'_>> = self.runs().map(preview::Run::from).collect();
        preview::render(project, &runs)
    }

    /// The joint box of every visible shape, mm.
    #[must_use]
    pub fn shapes_bounds(&self) -> Option<Rect> {
        self.bounds
    }

    /// The joint box of every visible shape and every visible bitmap's
    /// footprint, mm: what *Zoom to fit* frames besides the stock, so a
    /// project of pictures alone has content.
    #[must_use]
    pub fn content_bounds(&self) -> Option<Rect> {
        self.bitmaps
            .iter()
            .fold(self.bounds, |acc, b| Some(join(acc, b.footprint)))
    }

    /// The joint box of the visible shapes among `ids`, mm (Zoom to
    /// selection).
    #[must_use]
    pub fn bounds_of(&self, ids: &[InstanceId]) -> Option<Rect> {
        ids.iter()
            .filter_map(|id| self.shape(id)?.bounds)
            .fold(None, |acc, b| Some(join(acc, b)))
    }
}

/// What a stroke of a toolpath is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeKind {
    /// A rapid: thin, grey, dashed.
    Rapid,
    /// A cutting move with travel in XY, or one that rises: solid in the
    /// operation's colour.
    Cut,
    /// A cutting move straight down: a plunge mark at its XY.
    Plunge,
}

/// One move of a toolpath as the Viewport draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    /// What it is.
    pub kind: StrokeKind,
    /// Where the tool was, mm.
    pub from: Point3,
    /// Where the move takes it, mm.
    pub to: Point3,
    /// For an arc, its centre and whether it turns counter-clockwise
    /// (viewed from +Z, Y-up).
    pub arc: Option<(Point, bool)>,
}

/// The fewest chords a flattened arc takes, so a full turn stays round.
const MIN_ARC_CHORDS: usize = 4;
/// The most chords a flattened arc takes.
const MAX_ARC_CHORDS: usize = 4096;

impl Stroke {
    /// The stroke's path, mm, from `from` to `to`: an arc flattened so no
    /// chord strays more than `tolerance_mm` from it, its Z interpolated
    /// along the sweep (a helix); a line as its two ends. An arc that ends
    /// where it starts is a full turn, as G-code reads it. Display only.
    #[must_use]
    pub fn points(&self, tolerance_mm: f64) -> Vec<Point3> {
        let Some((centre, ccw)) = self.arc else {
            return vec![self.from, self.to];
        };
        let (from, to) = (xy(self.from), xy(self.to));
        let radius = from.distance_to(centre);
        if radius <= EPS_MM {
            return vec![self.from, self.to];
        }
        let sweep = if from.distance_to(to) <= EPS_MM {
            if ccw {
                std::f64::consts::TAU
            } else {
                -std::f64::consts::TAU
            }
        } else {
            dc_geometry::Arc::from_ends(from, to, centre, ccw).sweep_rad
        };
        let tolerance = tolerance_mm.clamp(EPS_MM, radius);
        let step = 2.0 * (1.0 - tolerance / radius).acos();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a positive chord count, clamped to MAX_ARC_CHORDS"
        )]
        let chords = if step > 0.0 {
            ((sweep.abs() / step).ceil() as usize).clamp(MIN_ARC_CHORDS, MAX_ARC_CHORDS)
        } else {
            MAX_ARC_CHORDS
        };
        let start = (from.y - centre.y).atan2(from.x - centre.x);
        let mut points = Vec::with_capacity(chords + 1);
        points.push(self.from);
        for k in 1..chords {
            #[allow(clippy::cast_precision_loss, reason = "under 4096 chords")]
            let t = k as f64 / chords as f64;
            let angle = start + sweep * t;
            points.push(Point3::new(
                centre.x + radius * angle.cos(),
                centre.y + radius * angle.sin(),
                self.from.z + (self.to.z - self.from.z) * t,
            ));
        }
        points.push(self.to);
        points
    }
}

/// The XY of `p`.
const fn xy(p: Point3) -> Point {
    Point::new(p.x, p.y)
}

/// Two Z values closer than this are one level, mm (`--preview`'s).
const Z_EPS_MM: f64 = 1e-6;
/// A move shorter than this in XY has no XY extent, mm (`--preview`'s).
const XY_EPS_MM: f64 = 1e-9;

/// Every move of `toolpath` as a stroke, in order: the moves the Viewport
/// draws (acceptance 79: same count, same end points). The first move
/// only places the tool and a dwell does not move it, so neither is a
/// stroke. A cutting move with no XY extent going down is a plunge.
#[must_use]
pub fn strokes(toolpath: &Toolpath) -> Vec<Stroke> {
    let mut out = Vec::with_capacity(toolpath.moves.len());
    let mut at: Option<Point3> = None;
    for m in &toolpath.moves {
        if m.is_dwell() {
            continue;
        }
        let Some(from) = at.replace(m.to) else {
            continue;
        };
        let arc = match m.kind {
            MoveKind::ArcCw { centre } => Some((centre, false)),
            MoveKind::ArcCcw { centre } => Some((centre, true)),
            _ => None,
        };
        let kind = if m.is_rapid() {
            StrokeKind::Rapid
        } else if arc.is_none()
            && xy(from).distance_to(xy(m.to)) <= XY_EPS_MM
            && m.to.z < from.z - Z_EPS_MM
        {
            StrokeKind::Plunge
        } else {
            StrokeKind::Cut
        };
        out.push(Stroke {
            kind,
            from,
            to: m.to,
            arc,
        });
    }
    out
}
