// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Simulate step's Viewport (phase 6 functional spec, capabilities
//! 107 to 118; `docs/specs/phase-6/design.md`, "The renderer"): the
//! simulated stock in 3D, turned, slid and zoomed with the pointer, with
//! the transport that plays the job over it.
//!
//! [`SimView`] is the step's own state, the window's and never the
//! project's: the camera, the simulation being shown with its playback,
//! and the renderer. The simulation itself is `dc_app`'s
//! (`App::sim_built`); this follows it, so a newer one replaces what is
//! shown when it lands and the last one stays on screen until then,
//! dimmed. Nothing here is saved, and nothing here reaches a program
//! (S22).
//!
//! A model is drawn as its own triangles, with the stock (phase 7,
//! capability 133; ADR-0003's amendment of 2026-12-06): the Model layer
//! adds the project's models to the picture and changes nothing else of
//! it. The stock is still the heightfield the cut leaves, its tints,
//! the tool and the read-out are still its own, and Stock opacity says
//! how much of the models it hides: all it covers at 100 %, and below
//! that it is a veil over them. While nothing is cut (a model and no
//! operation) the models stand in the stock's outline. A view that
//! shows a model may look at it from under the bed.
//!
//! A stock cut from both sides (two-sided functional spec, capability
//! 166; `docs/specs/phase-7/two-sided-design.md`, "The renderer") is
//! drawn from two fields: the top face as ever, and under it the bottom
//! face, laid out on the top's cells through the one turn
//! (`dc_app::sim::Underside`). The picture stays in project space: the
//! top face is up and the bed where it was, a cell where the faces meet
//! is open from above and from below, and while the bottom side plays
//! its tool comes from below and its toolpath is drawn where it cuts,
//! both through the turn. The view turns freely under such a stock, and
//! never by itself. The transport is one clock over both sides, and the
//! side the clock is in is told to the side switch.
//!
//! Without a wgpu device (egui's CPU test harness) there is no picture:
//! the card, the pills and the transport are drawn all the same, so the
//! window's tests read them.

mod controls;
mod mesh_worker;
pub(crate) mod renderer;

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use dc_app::App;
use dc_app::sim::{
    Blocked, Box3, Built, Hit, Layers, OrbitCamera, Shading, SimState, Speed, Transport, Underside,
    View3, checks_gouges, drawn_key, drawn_models, joined, probe, tool_mesh,
};
use dc_app::{StrKey, operations};
use dc_geometry::Point3;
use dc_job::sim::{CellSpec, Checkpoints, Grid, Heightfield, OPEN_MM, Playback, Quality};
use dc_project::{Board, Face, Flip, OriginZ, Stock};
use eframe::egui::{self, MouseWheelUnit, Rect, Sense, Ui};
use eframe::egui_wgpu;

use crate::keyboard::{self, Command as Shortcut};
use crate::shell::focus;
use crate::shell::theme::{self, Palette};
use crate::shell::window::{Action, FrameState, shortcut_action};
use crate::viewport::{self, Margins};
use crate::widgets::card::mask_corners;
use renderer::{Extent, Line, Look, Placed, RenderError, Shot, StockRenderer, UnderCells};

/// Zoom per scrolled point: PureCutCNC's `exp(Δ · 0.0015)` (design,
/// "The camera and the read-out").
const ZOOM_PER_POINT: f64 = 0.0015;
/// How much of the last result shows while a newer one is made: it is
/// dimmed toward the Viewport's own colour.
const STALE_OPACITY: f32 = 0.55;
/// How much further back than a fit the view stands from places it was
/// asked to frame.
const FRAME_ROOM: f64 = 1.6;
/// The longest chord an arc of the toolpath is drawn with, mm, and the
/// most chords one arc gets.
const CHORD_MM: f64 = 1.0;
const MOST_CHORDS: u32 = 96;
/// The origin's axes, as a part of the board's longest side (upstream's
/// triad), and their least length, mm.
const AXIS_PART: f64 = 0.05;
const AXIS_MIN_MM: f64 = 5.0;

/// A hash of `value`: what a buffer on the GPU was made of.
fn key(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// A point as the renderer takes it: narrowed here, at its edge.
#[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
const fn narrowed(p: Point3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// The lines drawn over the stock (capability 117): the cutting moves of
/// the runs `shown` of `built` in their operation's colour and their
/// rapids dashed, as `layers` has them on, the origin's three axes from
/// `origin`, and the twelve edges of `outline`, the stock's box, while
/// the stock itself is not drawn. A run is its place in the whole job:
/// a bottom side's moves, which are in the bottom side's frame, are
/// drawn where they cut, through the turn.
fn lines(
    built: Option<&Built>,
    shown: std::ops::Range<usize>,
    layers: Layers,
    palette: &Palette,
    origin: Option<(Point3, f64)>,
    outline: Option<Box3>,
) -> Vec<Line> {
    let mut lines = Vec::new();
    if let Some(stock) = outline {
        let corners = stock.corners();
        // Two corners a bit apart are an edge: their numbers differ in
        // one of X, Y and Z.
        for (a, from) in corners.iter().enumerate() {
            for (b, to) in corners.iter().enumerate().skip(a + 1) {
                if (a ^ b).is_power_of_two() {
                    lines.push(Line {
                        a: narrowed(*from),
                        b: narrowed(*to),
                        colour: palette.viewport_stock,
                        dashed: false,
                    });
                }
            }
        }
    }
    if let Some(built) = built.filter(|_| layers.toolpath || layers.rapids) {
        for (face, planned, run) in shown.filter_map(|k| built.run(k)) {
            let turn = built
                .bottom
                .as_ref()
                .filter(|_| face == Face::Bottom)
                .map(|bottom| bottom.turn);
            let placed = |p: Point3| turn.map_or(p, |turn| turn.point3(p));
            let colour = palette.operation(operations::colour_at(planned.op_index));
            for mv in &run.moves {
                let cuts = mv.cuts();
                if !(if cuts { layers.toolpath } else { layers.rapids }) {
                    continue;
                }
                // An arc is drawn as chords; a straight move as itself.
                let chords = if mv.arc.is_some() {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a count of chords, held to a small range"
                    )]
                    let wanted = (mv.length_mm() / CHORD_MM).ceil().max(1.0) as u32;
                    wanted.min(MOST_CHORDS)
                } else {
                    1
                };
                for k in 0..chords {
                    let at = |k: u32| placed(mv.point_at(f64::from(k) / f64::from(chords)));
                    lines.push(Line {
                        a: narrowed(at(k)),
                        b: narrowed(at(k + 1)),
                        colour: if cuts { colour } else { palette.viewport_rapid },
                        dashed: !cuts,
                    });
                }
            }
        }
    }
    if let Some((zero, length_mm)) = origin.filter(|_| layers.origin) {
        for (dx, dy, dz) in [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)] {
            lines.push(Line {
                a: narrowed(zero),
                b: narrowed(Point3::new(
                    zero.x + dx * length_mm,
                    zero.y + dy * length_mm,
                    zero.z + dz * length_mm,
                )),
                colour: palette.viewport_axis,
                dashed: false,
            });
        }
    }
    lines
}

/// What the transport and the camera can be asked from outside the
/// Viewport: a key, a menu row, a row of the step's panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SimAct {
    /// Play when paused, pause when playing.
    PlayPause,
    /// The stock as it is this many seconds into the job.
    Scrub(f64),
    /// The stock as this run of the plan leaves it.
    ToRunEnd(usize),
    /// To the end of the operation before the playback's place.
    Previous,
    /// To the end of the operation at the playback's place.
    Next,
    /// This many cutting moves on, or back.
    StepMoves(i64),
    /// Play at this speed.
    Speed(Speed),
    /// One speed up.
    Faster,
    /// One speed down.
    Slower,
    /// Take up a named view.
    View(View3),
    /// Frame the stock.
    Fit,
    /// Frame this box: the places of an operation's uncut material.
    Frame(Box3),
    /// The side switch was pressed for this side: the stock as that
    /// side leaves it, unless the playback is in that side's part
    /// (`Transport::show_side`).
    ShowSide(Face),
}

/// What the rest of the window reads of the playback this frame: the
/// step panel's rows and the transport.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct SimFrame {
    /// The time into the job the stock is shown at, seconds.
    pub time_s: f64,
    /// The job's length, seconds.
    pub total_s: f64,
    /// Whether it is playing.
    pub playing: bool,
    /// Whether the stock shown is the finished one.
    pub finished: bool,
    /// When a two-sided job turns the stock over, seconds into it.
    pub turn_s: Option<f64>,
    /// Whether the playback stands on the turn.
    pub at_turn: bool,
    /// When the plug of an Inlay on the model's surface is glued in,
    /// seconds into the job.
    pub glue_up_s: Option<f64>,
    /// Whether the playback stands on the glue-up, where it stopped.
    pub at_glue_up: bool,
    /// Which stop after an operation the playback stands on, where it
    /// stopped (stop-after spec, capability 243): its place among the
    /// job's stops.
    pub at_pause: Option<usize>,
}

/// What an uncut stock is made of, to know when to make it again.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Blank {
    width_mm: f64,
    height_mm: f64,
    thickness_mm: f64,
    quality: Quality,
}

/// The stock on screen and its playback.
#[derive(Debug)]
struct Shown {
    /// The simulation shown; `None` for the uncut stock of a project that
    /// cannot be simulated.
    built: Option<Arc<Built>>,
    /// What the uncut stock was made of.
    blank: Option<Blank>,
    transport: Transport,
    shading: Shading,
    /// The bottom face of a stock cut from both sides, on the top
    /// face's cells, as the playback has it; and its check's flags.
    under: Option<(Underside, Vec<u8>)>,
    /// Whether every cell is on the GPU.
    uploaded: bool,
}

/// The Simulate step's view state.
#[derive(Default)]
pub(crate) struct SimView {
    /// The window's wgpu state; `None` under the CPU test harness.
    render_state: Option<egui_wgpu::RenderState>,
    renderer: Option<StockRenderer>,
    camera: Option<OrbitCamera>,
    /// The box the camera last framed, to fit again when it changes.
    framed: Option<Box3>,
    /// Whether the view is as Fit left it: it then follows the card's
    /// size and the stock's.
    fitted: bool,
    fit_pending: bool,
    shown: Option<Shown>,
    /// What the pointer is over.
    hover: Option<Hit>,
    /// Why the stock cannot be drawn, when it cannot.
    error: Option<RenderError>,
    /// What the models on the GPU were made of
    /// ([`dc_app::sim::drawn_key`]): they are sent again only when a
    /// model or where it stands changes.
    models_key: Option<u64>,
    /// Why the models cannot be drawn, when they cannot.
    model_error: Option<RenderError>,
    /// The large models whose triangles are being made on threads of
    /// their own (`mesh_worker`), by [`dc_project::Model::key`].
    meshes_coming: Vec<(u64, mesh_worker::Landing)>,
    /// Whether the stock is being dragged, for the floating controls.
    dragging: bool,
    /// The side the playback is in, which the side switch follows.
    clock_side: Option<Face>,
    /// What the side switch and the playback did to the view, and
    /// whether the user has moved it since (the maintainer's decisions
    /// of 2026-12-07).
    side_view: dc_app::sim::SideView,
}

impl std::fmt::Debug for SimView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SimView")
            .field("camera", &self.camera)
            .field("fitted", &self.fitted)
            .finish_non_exhaustive()
    }
}

impl SimView {
    /// The view of a window whose wgpu state is `render_state`.
    pub(crate) fn new(render_state: Option<&egui_wgpu::RenderState>) -> Self {
        Self {
            render_state: render_state.cloned(),
            fitted: true,
            ..Self::default()
        }
    }

    /// The window's wgpu state, for what draws a surface the way the
    /// stock is drawn (the model sheet's preview); `None` under the CPU
    /// test harness.
    pub(crate) const fn render_state(&self) -> Option<&egui_wgpu::RenderState> {
        self.render_state.as_ref()
    }

    /// What the playback shows this frame.
    pub(crate) fn frame_info(&self) -> SimFrame {
        self.shown.as_ref().map_or_else(SimFrame::default, |shown| {
            let transport = &shown.transport;
            SimFrame {
                time_s: transport.shown_s(),
                total_s: transport.total_s(),
                playing: transport.playing(),
                finished: transport.is_finished(),
                turn_s: transport.turn_s(),
                at_turn: transport.at_turn(),
                glue_up_s: transport.stop_s(),
                at_glue_up: transport.at_stop(),
                at_pause: transport.at_pause(),
            }
        })
    }

    /// The camera, once a stock has been shown.
    pub(crate) const fn camera(&self) -> Option<OrbitCamera> {
        self.camera
    }

    /// The stock's last picture, read back from the GPU
    /// ([`StockRenderer::picture`]).
    pub(crate) fn picture(&self) -> Option<egui::ColorImage> {
        self.renderer.as_ref()?.picture()
    }

    /// The speed the transport plays at, when there is a job.
    pub(crate) fn speed(&self) -> Option<Speed> {
        self.shown.as_ref().map(|shown| shown.transport.speed())
    }

    /// Follows `app`'s simulation: a newer one of the board shown takes
    /// the place of what is on screen, at its end; a project that cannot
    /// be simulated shows its stock uncut (capability 108).
    pub(crate) fn follow(&mut self, app: &App) {
        let refused = matches!(
            app.sim_blocked(),
            Some(Blocked::NoOperations | Blocked::Errors(_))
        );
        if let Some(built) = app.sim_built().filter(|_| !refused) {
            let same = self
                .shown
                .as_ref()
                .and_then(|shown| shown.built.as_ref())
                .is_some_and(|shown| Arc::ptr_eq(shown, built));
            if !same {
                let speed = app
                    .prefs()
                    .sim
                    .speed
                    .unwrap_or_else(|| Speed::opening(built.total_s()));
                let under = built.bottom.as_ref().map(|bottom| {
                    let seen = Underside::of(built.finished.grid(), &bottom.finished, &bottom.turn);
                    let flags = seen.flags(&bottom.comparison.flags);
                    (seen, flags)
                });
                self.shown = Some(Shown {
                    built: Some(Arc::clone(built)),
                    blank: None,
                    transport: built.transport(speed),
                    shading: Shading::default(),
                    under,
                    uploaded: false,
                });
            }
            return;
        }
        // The stock as it lies, uncut: only the project's own board has
        // a size before a simulation says the male board's.
        let stock = &app.project().stock;
        let blank = stock
            .thickness_mm
            .filter(|_| app.sim_board() == Board::Female)
            .map(|thickness_mm| Blank {
                width_mm: stock.width_mm,
                height_mm: stock.height_mm,
                thickness_mm,
                quality: app.prefs().sim.quality,
            });
        if self
            .shown
            .as_ref()
            .is_some_and(|shown| shown.built.is_none())
            && self.shown.as_ref().and_then(|shown| shown.blank) == blank
        {
            return;
        }
        self.shown = blank.and_then(|blank| {
            let grid = Grid::of(
                blank.width_mm,
                blank.height_mm,
                CellSpec::Quality(blank.quality),
            )
            .ok()?;
            let field = Heightfield::uncut(grid, blank.thickness_mm).ok()?;
            let playback = Playback::at_end(
                Arc::from(Vec::new()),
                Checkpoints::default(),
                Arc::new(field),
            );
            Some(Shown {
                built: None,
                blank: Some(blank),
                transport: Transport::new(playback, Speed::default()),
                shading: Shading::default(),
                under: None,
                uploaded: false,
            })
        });
    }

    /// The box of the stock shown, from the bed to its top.
    fn bounds(&self) -> Option<Box3> {
        let field = self.shown.as_ref()?.transport.field();
        let grid = field.grid();
        Some(Box3 {
            min: Point3::new(0.0, 0.0, 0.0),
            max: Point3::new(grid.width_mm(), grid.height_mm(), field.top_z_mm()),
        })
    }

    /// The runs of the plan that end an operation: where Previous and
    /// Next stop.
    fn operation_ends(&self) -> Vec<usize> {
        let Some(built) = self.shown.as_ref().and_then(|shown| shown.built.as_ref()) else {
            return Vec::new();
        };
        // The whole job's runs, both sides': a side's last run ends
        // its operation, whatever the next side begins with.
        let runs: Vec<_> = built.planned().collect();
        runs.iter()
            .enumerate()
            .filter(|(k, (face, run))| {
                runs.get(k + 1)
                    .is_none_or(|(next_face, next)| next.op != run.op || next_face != face)
            })
            .map(|(k, _)| k)
            .collect()
    }

    /// The 3D view for side `face` of a stock turned over by `flip`: the
    /// side switch pressed (`by_switch`), or the playback gone into that
    /// side's part ([`dc_app::sim::SideView`]).
    pub(crate) fn turn_view(&mut self, face: Face, flip: Flip, by_switch: bool) {
        let bounds = self.bounds();
        let (Some(camera), Some(bounds)) = (self.camera.as_mut(), bounds) else {
            return;
        };
        let was = *camera;
        if by_switch {
            self.side_view.pressed(camera, face, flip, bounds);
        } else {
            self.side_view.followed(camera, face, flip, bounds);
        }
        if *camera != was {
            // A preset framed follows the card's size; a view put back
            // is as it was.
            self.fitted = camera.view().is_some();
        }
    }

    /// Does what a key, a menu row or the step's panel asked.
    pub(crate) fn act(&mut self, act: SimAct) {
        let ends = self.operation_ends();
        let bounds = self.bounds();
        match act {
            SimAct::View(view) => {
                if let (Some(camera), Some(bounds)) = (self.camera.as_mut(), bounds) {
                    camera.preset(view);
                    camera.fit(bounds);
                    self.fitted = true;
                    self.side_view.moved_by_hand();
                }
                return;
            }
            SimAct::Fit => {
                self.fit_pending = true;
                self.side_view.moved_by_hand();
                return;
            }
            SimAct::Frame(around) => {
                self.side_view.moved_by_hand();
                if let Some(camera) = self.camera.as_mut() {
                    camera.fit(around);
                    // Room round the places, for what they are part of
                    // and for the pills at the card's edges.
                    camera.distance_mm *= FRAME_ROOM;
                    self.fitted = false;
                }
                return;
            }
            _ => {}
        }
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        let transport = &mut shown.transport;
        match act {
            SimAct::PlayPause => transport.toggle(),
            SimAct::Scrub(t_s) => transport.scrub(t_s),
            SimAct::ToRunEnd(run) => transport.to_run_end(run),
            SimAct::StepMoves(n) => transport.step_moves(n),
            SimAct::Speed(speed) => transport.set_speed(speed),
            SimAct::Faster => transport.set_speed(transport.speed().faster()),
            SimAct::Slower => transport.set_speed(transport.speed().slower()),
            SimAct::ShowSide(face) => transport.show_side(face),
            SimAct::Previous | SimAct::Next => {
                // The run being cut, or the one about to be: the runs
                // before it are whole.
                let now = transport.shown_s();
                let at = (0..transport.runs())
                    .find(|run| {
                        transport
                            .run_span_s(*run)
                            .is_some_and(|(_, end)| end > now + 1e-9)
                    })
                    .unwrap_or_else(|| transport.runs());
                if act == SimAct::Next {
                    if let Some(end) = ends.iter().find(|end| **end >= at) {
                        transport.to_run_end(*end);
                    }
                } else if let Some(end) = ends.iter().rev().find(|end| **end + 1 < at) {
                    transport.to_run_end(*end);
                } else {
                    transport.scrub(0.0);
                }
            }
            SimAct::View(_) | SimAct::Fit | SimAct::Frame(_) => {}
        }
    }

    /// One frame of the stock in `pane`: the playback moved on, the
    /// changed cells sent to the GPU, the pointer's gestures taken, and
    /// the picture drawn.
    fn stock(&mut self, ui: &Ui, pane: Rect, response: &egui::Response, state: &FrameState<'_>) {
        let palette = Palette::current(ui);
        let prefs = state.prefs.sim;
        let Some(bounds) = self.bounds() else {
            return;
        };
        if self.renderer.is_none()
            && let Some(render_state) = &self.render_state
        {
            self.renderer = Some(StockRenderer::new(render_state));
        }
        let Some(shown) = self.shown.as_mut() else {
            return;
        };
        // The playback, by the time since the last frame.
        let dt_s = f64::from(ui.input(|i| i.stable_dt));
        if shown.transport.frame(dt_s) {
            ui.ctx().request_repaint();
        }
        let dirty = shown.transport.take_dirty();
        let under_dirty = shown.transport.take_under_dirty();
        self.clock_side = shown.transport.side();
        // A stock cut from both sides: its underside is there to be
        // looked at, as a model's is.
        let two_sided = shown
            .built
            .as_ref()
            .is_some_and(|built| built.bottom.is_some());
        // The Model layer (phase 7, capability 133): the models, as
        // their own triangles, with the stock. With no run to show the
        // models are what there is to see, whatever the layer says, and
        // the stock is only its outline: an uncut block would hide them
        // and says nothing.
        let alone = shown
            .built
            .as_ref()
            .is_some_and(|built| built.run_count() == 0);
        let shows_model = state.app.shows_a_model() && (prefs.layers.model || alone);
        let stock_drawn = !(shows_model && alone);
        let mut models_box = None;
        if !shows_model && self.model_error.take().is_some() {
            // Asked for again, they are tried again.
            self.models_key = None;
        }
        if let (true, Some(renderer)) = (shows_model, self.renderer.as_mut()) {
            let drawn = drawn_models(state.app.project(), state.app.scene().models());
            models_box = drawn.iter().map(|model| model.bounds).reduce(joined);
            let models_key = drawn_key(&drawn);
            if self.models_key != Some(models_key) {
                self.models_key = Some(models_key);
                self.model_error = None;
                let keys: Vec<u64> = drawn.iter().map(|model| model.key).collect();
                renderer.keep_meshes(&keys);
                self.meshes_coming.retain(|(key, _)| keys.contains(key));
                for model in &drawn {
                    if renderer.has_mesh(model.key)
                        || self.meshes_coming.iter().any(|(key, _)| *key == model.key)
                    {
                        continue;
                    }
                    // A large model's triangles are made on a thread of
                    // their own and sent when they land, below.
                    if mesh_worker::is_large(model.model)
                        && let Some(landing) = mesh_worker::start(model.model)
                    {
                        self.meshes_coming.push((model.key, landing));
                        continue;
                    }
                    // A model that cannot be read is not drawn:
                    // validation says what is wrong with it.
                    let Some(vertices) = mesh_worker::made(model.model) else {
                        continue;
                    };
                    if let Err(error) = renderer.set_mesh_vertices(model.key, &vertices) {
                        self.model_error = Some(error);
                    }
                }
                renderer.set_models(models_key, || {
                    drawn
                        .iter()
                        .map(|model| Placed::of(model.key, model.place))
                        .collect()
                });
            }
        }
        // The large models' triangles that have landed since the last
        // frame; while any is on its way the view is drawn again.
        if let Some(renderer) = self.renderer.as_mut() {
            let mut failed = None;
            self.meshes_coming.retain(|(key, landing)| {
                match landing.try_recv() {
                    Ok(Some(vertices)) => {
                        if let Err(error) = renderer.set_mesh_vertices(*key, &vertices) {
                            failed = Some(error);
                        }
                        false
                    }
                    // It cannot be read, or its thread is gone.
                    Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
                    Err(std::sync::mpsc::TryRecvError::Empty) => true,
                }
            });
            if failed.is_some() {
                self.model_error = failed;
            }
            if !self.meshes_coming.is_empty() {
                ui.ctx().request_repaint();
            }
        }
        if let Some(renderer) = self.renderer.as_mut() {
            let flags = shown
                .built
                .as_ref()
                .map(|built| built.comparison.flags.as_slice());
            let field = shown.transport.field();
            let whole = !shown.uploaded;
            let sent = if whole {
                shown.shading = Shading::of(field);
                shown.uploaded = true;
                renderer.upload(field, &shown.shading, flags, None)
            } else if let Some(changed) = dirty {
                let around = shown.shading.update(field, changed);
                renderer.upload(field, &shown.shading, flags, Some(around))
            } else {
                Ok(())
            };
            self.error = sent.err();
            // The underside, after the top face whose grid it shares:
            // whole with it, else the cells the bottom's playback
            // changed, found on the top's cells through the turn.
            if let (Some((seen, seen_flags)), Some(below), Some(built), None) = (
                shown.under.as_mut(),
                shown.transport.under(),
                shown.built.as_ref(),
                self.error,
            ) {
                let cells = [field.grid().nx(), field.grid().ny()];
                let first_run = u16::try_from(built.plan.runs.len()).unwrap_or(u16::MAX - 1);
                let changed = if whole || !renderer.has_under() {
                    if let Some(bottom) = &built.bottom {
                        *seen = Underside::of(field.grid(), below, &bottom.turn);
                    }
                    Some(None)
                } else {
                    under_dirty.map(|changed| Some(seen.update(below, changed)))
                };
                if let Some(changed) = changed {
                    renderer.upload_under(
                        &UnderCells {
                            cells,
                            z_mm: seen.z_mm(),
                            owners: seen.owners(),
                            shading: seen.shading(),
                            flags: Some(seen_flags.as_slice()),
                            first_run,
                        },
                        changed,
                    );
                }
            }
        }

        // The camera: the card's size, Fit, then the pointer.
        let viewport_px = (f64::from(pane.width()), f64::from(pane.height()));
        let camera = self
            .camera
            .get_or_insert_with(|| OrbitCamera::framing(bounds, viewport_px));
        let resized = (camera.viewport_px.0 - viewport_px.0).abs() > 0.5
            || (camera.viewport_px.1 - viewport_px.1).abs() > 0.5;
        camera.viewport_px = viewport_px;
        // Only a view that shows a model, or a stock cut from both
        // sides, looks from under the bed.
        if !shows_model && !two_sided {
            camera.hold_above();
        }
        if self.fit_pending || (self.fitted && (resized || self.framed != Some(bounds))) {
            camera.fit(bounds);
            self.fit_pending = false;
            self.fitted = true;
        }
        self.framed = Some(bounds);
        let at = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| pane.contains(*p) && response.contains_pointer())
            .map(|p| (f64::from(p.x - pane.left()), f64::from(p.y - pane.top())));
        let mut moved = false;
        if response.dragged() {
            let delta = response.drag_delta();
            let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
            // Capability 111: the right or middle button, or Shift,
            // slides; a plain drag turns.
            let slides = response.dragged_by(egui::PointerButton::Secondary)
                || response.dragged_by(egui::PointerButton::Middle)
                || ui.input(|i| i.modifiers.shift);
            if slides {
                camera.pan(dx, dy);
            } else if shows_model || two_sided {
                // A model's underside is there to be looked at, and a
                // two-sided stock's.
                camera.orbit_free(dx, dy);
            } else {
                camera.orbit(dx, dy);
            }
            moved = dx.abs() > 0.0 || dy.abs() > 0.0;
        }
        self.dragging = response.dragged();
        if let Some(at) = at {
            ui.input(|input| {
                for event in &input.events {
                    match *event {
                        // A pinch's factor is over 1 to come closer.
                        egui::Event::Zoom(factor) if factor > 0.0 => {
                            camera.zoom_about(at, 1.0 / f64::from(factor));
                            moved = true;
                        }
                        egui::Event::MouseWheel { unit, delta, .. } => {
                            let points = match unit {
                                MouseWheelUnit::Point => delta,
                                MouseWheelUnit::Line => delta * viewport::POINTS_PER_LINE,
                                MouseWheelUnit::Page => delta * pane.height(),
                            };
                            let notch = f64::from(points.y + points.x);
                            camera.zoom_about(at, (-notch * ZOOM_PER_POINT).exp());
                            moved = true;
                        }
                        _ => {}
                    }
                }
            });
        }
        if moved {
            self.fitted = false;
            self.side_view.moved_by_hand();
        }
        let camera = *camera;

        // What the pointer is over, for the read-out.
        let field = shown.transport.field();
        // The read-out is the stock's, a model in front of it or not:
        // it reads where the cut left the stock. With no stock drawn it
        // says nothing.
        // It reads the top face: from under a two-sided stock it says
        // nothing, where it would name a place the eye cannot see.
        let from_below = two_sided && camera.eye().z < 0.0;
        self.hover = at
            .filter(|_| !response.dragged() && stock_drawn && !from_below)
            .and_then(|at| probe(field, camera.ray(at)));

        // The picture.
        let drawable = self.error.is_none() && self.model_error.is_none();
        let Some(renderer) = self.renderer.as_mut().filter(|_| drawable) else {
            return;
        };
        let Some(render_state) = &self.render_state else {
            return;
        };
        let grid = field.grid();
        let finished = shown.transport.is_finished();
        // The tool, where the playback has it (capability 115).
        // The tool cuts the stock: with no stock drawn it is not either.
        let pose = shown
            .transport
            .pose()
            .filter(|_| prefs.layers.tool && stock_drawn);
        // The bottom side's tool is in the bottom side's frame: it is
        // drawn where it is in project space, through the turn, and
        // comes from below.
        let tool_from_below = pose.is_some() && shown.transport.pose_face() == Face::Bottom;
        let tool_tip = pose.zip(shown.built.as_ref()).and_then(|(pose, built)| {
            let (_, _, run) = built.run(pose.run)?;
            let cutter = run.cutter.cutter;
            renderer.set_tool(key((Arc::as_ptr(built) as usize, pose.run)), || {
                tool_mesh(&cutter)
            });
            let tip = match &built.bottom {
                Some(bottom) if tool_from_below => bottom.turn.point3(pose.tip),
                _ => pose.tip,
            };
            Some(narrowed(tip))
        });
        // The toolpath of the operation being shown, and the origin.
        let project = state.app.project();
        let board = Stock {
            width_mm: grid.width_mm(),
            height_mm: grid.height_mm(),
            thickness_mm: Some(field.top_z_mm()),
            sides: project.stock.sides,
        };
        let zero = project.origin.xy.point_mm(&board);
        let zero = Point3::new(
            zero.x,
            zero.y,
            match project.origin.z {
                OriginZ::StockTop => field.top_z_mm(),
                OriginZ::StockBottom => 0.0,
            },
        );
        let axis_mm = (grid.width_mm().max(grid.height_mm()) * AXIS_PART).max(AXIS_MIN_MM);
        let run_shown = shown.built.as_ref().and_then(|built| {
            // The whole job's runs, both sides'.
            let runs: Vec<_> = built.planned().collect();
            let last = runs.len().checked_sub(1)?;
            // The run being cut; at the moment between two, the one just
            // cut, whose path lies on the stock it left.
            let (run, between) = shown.transport.place();
            let at = if finished {
                last
            } else if between {
                run.saturating_sub(1).min(last)
            } else {
                run.min(last)
            };
            let of = runs.get(at)?;
            let same = |other: &(Face, &dc_job::simulate::PlannedRun)| {
                other.0 == of.0 && other.1.op == of.1.op
            };
            let first = runs.iter().position(same)?;
            let count = runs.iter().skip(first).take_while(|run| same(run)).count();
            Some(first..first + count)
        });
        let layers = prefs.layers;
        let built = shown.built.as_deref();
        let run_range = run_shown.clone().unwrap_or(0..0);
        let lines_key = key((
            shown
                .built
                .as_ref()
                .map(|built| Arc::as_ptr(built) as usize),
            run_range.start,
            (layers.toolpath, layers.rapids, layers.origin, palette.dark),
            (zero.x.to_bits(), zero.y.to_bits(), zero.z.to_bits()),
            stock_drawn,
            (
                bounds.max.x.to_bits(),
                bounds.max.y.to_bits(),
                bounds.max.z.to_bits(),
            ),
        ));
        // The stock that is not drawn is still where the models stand.
        let outline = (!stock_drawn).then_some(bounds);
        renderer.set_lines(lines_key, || {
            lines(
                built,
                run_range,
                layers,
                palette,
                Some((zero, axis_mm)),
                outline,
            )
        });
        let look = Look {
            background: palette.viewport_bg,
            stock: palette.sim_stock,
            bed: prefs.layers.bed.then_some(palette.sim_bed),
            colouring: prefs.colouring,
            runs: shown.built.as_ref().map_or_else(Vec::new, |built| {
                built
                    .planned()
                    .map(|(_, run)| palette.operation(operations::colour_at(run.op_index)))
                    .collect()
            }),
            ramp: palette.depth_ramp,
            // The check is of the finished stock (capability 120).
            uncut: (prefs.uncut_shown && finished && shown.built.is_some())
                .then_some(palette.status_warning.stroke),
            // Gouges need no switch (phase 7, capability 152): on the
            // finished stock whenever the simulation checks for them.
            // The tints are the stock's, the Model layer on or off; a
            // model drawn with it carries none, and where the stock is
            // cut below a model the model stands through it.
            gouge: (finished && shown.built.as_deref().is_some_and(checks_gouges))
                .then_some(palette.status_gouge),
            tool: (palette.sim_tool, palette.sim_tool_shank),
            stock_opacity_percent: prefs.stock_opacity_percent(),
            model: shows_model.then_some(palette.sim_model),
            stock_drawn,
        };
        // The bed reaches past the board: the far plane must hold it.
        let margin = (grid.width_mm().max(grid.height_mm()) * 0.05).max(10.0);
        let scene = Box3 {
            min: Point3::new(-margin, -margin, 0.0),
            max: Point3::new(bounds.max.x + margin, bounds.max.y + margin, bounds.max.z),
        };
        // And a model that stands past the board.
        let scene = models_box.map_or(scene, |models| joined(scene, models));
        let pixels_per_point = ui.ctx().pixels_per_point();
        // Whole pixels, a card being a few thousand at most.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a card's size in pixels, never negative"
        )]
        let size_px = [
            (pane.width() * pixels_per_point).round().max(0.0) as u32,
            (pane.height() * pixels_per_point).round().max(0.0) as u32,
        ];
        // Where the depth ramp ends: on the stock, where phase 4's legend
        // ends, the deepest toolpath of the project; on the male board,
        // which that legend leaves out, its own deepest cut.
        let ramp = dc_app::view::DepthRamp::of(project, state.app.scene())
            .filter(|_| state.app.sim_board() == Board::Female);
        let deepest_mm = ramp.map_or_else(
            || {
                shown
                    .built
                    .as_ref()
                    .map_or(0.0, |built| built.facts.deepest_mm)
            },
            |ramp| ramp.top_z_mm - ramp.deepest_z_mm,
        );
        // The renderer's edge: lengths are narrowed here.
        #[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
        let extent = Extent {
            cell_mm: grid.cell_mm() as f32,
            top_mm: field.top_z_mm() as f32,
            width_mm: grid.width_mm() as f32,
            height_mm: grid.height_mm() as f32,
            deepest_mm: deepest_mm as f32,
            open_mm: two_sided.then_some(OPEN_MM as f32),
        };
        let shot = Shot {
            view_projection: camera.view_projection(scene).to_columns_f32(),
            eye: narrowed(camera.eye()),
            size_px,
            tool_tip,
            tool_from_below,
            pixels_per_point,
        };
        if let Some(texture) = renderer.draw(render_state, shot, &look, extent) {
            ui.painter_at(pane).image(
                texture,
                pane,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                theme::IMAGE_TINT,
            );
        }
    }
}

/// The Simulate step's keys (capability 126), read while no field is
/// typed in and no menu is open: the transport's, the views' and Fit.
/// They are taken before the window's controls see them, so Space plays
/// and does not also press the button a click left the focus on; a
/// control reached with Tab keeps Space for itself.
pub(crate) fn keys(ctx: &egui::Context, app: &App) -> Vec<Action> {
    if ctx.text_edit_focused() || egui::Popup::is_any_open(ctx) {
        return Vec::new();
    }
    let space_free = focus::space_free(ctx);
    let mut pressed = Vec::new();
    ctx.input_mut(|input| {
        for command in [
            Shortcut::SimPlayPause,
            Shortcut::SimPrevious,
            Shortcut::SimNext,
            Shortcut::SimStepBackTen,
            Shortcut::SimStepForwardTen,
            Shortcut::SimStepBack,
            Shortcut::SimStepForward,
            Shortcut::SimSlower,
            Shortcut::SimFaster,
            Shortcut::ViewHome,
            Shortcut::ViewTop,
            Shortcut::ViewFront,
            Shortcut::ViewRight,
            Shortcut::ViewBottom,
            Shortcut::FitView,
        ] {
            if command == Shortcut::SimPlayPause && !space_free {
                continue;
            }
            for _ in 0..keyboard::consume(input, command) {
                pressed.push(command);
            }
        }
    });
    pressed
        .into_iter()
        .filter_map(|command| shortcut_action(app, command))
        .collect()
}

/// The one sentence the card shows in place of a stock.
fn sentence(ui: &Ui, pane: Rect, text: &str) {
    let palette = Palette::current(ui);
    let galley = ui.painter().layout(
        text.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        palette.text_secondary,
        (pane.width() - 2.0 * theme::CARD_PADDING_PX).max(0.0),
    );
    let at = pane.center() - galley.size() / 2.0;
    ui.painter_at(pane)
        .galley(at, galley, palette.text_secondary);
}

/// Draws the Simulate step's Viewport in the central panel, `margins`
/// from the cards beside it; returns its rectangle.
pub(crate) fn show(
    ui: &mut Ui,
    state: &FrameState<'_>,
    view: &mut SimView,
    margins: Margins,
    out: &mut Vec<Action>,
) -> Rect {
    let palette = Palette::current(ui);
    egui::CentralPanel::no_frame()
        .frame(
            egui::Frame::NONE
                .fill(palette.surface_window)
                .inner_margin(margins.frame(0, viewport::BOTTOM_PX)),
        )
        .show(ui, |ui| {
            let strings = state.app.strings();
            let (pane, response) =
                ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
            let name = strings.get(StrKey::SimViewName);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Canvas, true, name));
            focus::outline(ui.ctx(), response.id, pane, theme::CARD_RADIUS_PX);
            let painter = ui.painter_at(pane);
            painter.rect_filled(pane, 0.0, palette.viewport_bg);
            view.stock(ui, pane, &response, state);
            // The timeline drives the side switch: while the playback
            // is in one side's part of a two-sided job, that side is
            // the one shown. The turn and the job's end are both
            // sides' moments, and say nothing.
            if let Some(face) = view.clock_side.take()
                && dc_app::sides::switched(state.app.project())
                && face != state.app.face()
            {
                out.push(Action::FollowSide(face));
                // The view goes with the switch, unless the user has
                // moved it by hand.
                if let Some(flip) = state.app.project().stock.sides.flip() {
                    view.turn_view(face, flip, false);
                }
            }
            if view.shown.is_none() {
                sentence(ui, pane, strings.get(StrKey::SimViewNoStock));
            } else if view.error.is_some() {
                sentence(ui, pane, strings.get(StrKey::SimViewTooFine));
            } else if view.model_error.is_some() {
                sentence(ui, pane, strings.get(StrKey::SimViewModelTooLarge));
            } else if !matches!(state.app.sim_state(), SimState::Current)
                && view
                    .shown
                    .as_ref()
                    .is_some_and(|shown| shown.built.is_some())
            {
                // The last result, dimmed, while a newer one is made.
                painter.rect_filled(
                    pane,
                    0.0,
                    palette.viewport_bg.gamma_multiply(1.0 - STALE_OPACITY),
                );
            }
            let opacity = viewport::controls::opacity(ui, view.dragging);
            let place = controls::Place {
                pane,
                right: pane.right() - margins.overlay_right,
                bottom: pane.bottom() - margins.overlay_bottom,
                opacity,
            };
            controls::show(ui, place, state, view, out);
            // Capability 116: the depth legend while By depth is on, hung
            // under Colour as the 2D Viewport hangs it. It is the
            // stock's: the male board is cut from its own top.
            let has_job = view
                .shown
                .as_ref()
                .is_some_and(|shown| shown.built.is_some());
            if has_job
                && state.prefs.sim.colouring == dc_app::sim::Colouring::Depth
                && state.app.sim_board() == Board::Female
                && let Some(legend) =
                    dc_app::view::depth_legend(state.app.project(), state.app.scene())
            {
                let mut fading = painter.clone();
                fading.set_opacity(opacity);
                let hung = egui::pos2(
                    place.right - theme::FLOAT_INSET_PX,
                    pane.top()
                        + theme::FLOAT_INSET_PX
                        + viewport::controls::PILL_PX
                        + viewport::controls::LEGEND_GAP_PX,
                );
                viewport::legend::draw_legend(ui, &fading, hung, state.app, &legend);
            }
            // The Viewport is a card: its corners go back to the
            // backdrop.
            mask_corners(&painter, pane, theme::CARD_RADIUS_PX, palette);
            pane
        })
        .inner
}
