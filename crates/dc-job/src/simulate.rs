// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! From generated runs to a simulation (phase 6 functional spec,
//! capability 108; `docs/specs/phase-6/design.md`, "Runs in order, and
//! what is reused"): the plan both shells hand to `dc-sim`.
//!
//! A [`Plan`] has the runs of each board in the order the programs cut
//! them. That order is the order of the generated runs: every enabled
//! operation in the project's order, each operation's runs in its own cut
//! order, the stock's before the male board's. `dc_gcode::emit_programs`
//! writes that sequence and only divides it into programs where the tool
//! changes; it never reorders it. The simulation therefore reads the runs
//! export writes (S22), whatever the split.
//!
//! Each toolpath move becomes a [`SimMove`] with its time: a cut's length
//! over its feed, a dwell's seconds, a rapid's length over the user's
//! `[estimate]` rapid rate, or no time when that is unset; all times the
//! user's scale factor. This is the estimator's arithmetic on the
//! toolpath, where the estimator reads the written program, so a run's
//! time here leaves out what only the program has: the spindle's spin-up
//! dwell, and what arc fitting does to a length.
//!
//! **Two sides** (two-sided functional spec, capability 166;
//! `docs/specs/phase-7/two-sided-design.md`, "The stock from both
//! faces"). The stock of a two-sided project is cut from the top and
//! then, turned over, from the bottom, and its plan says where the turn
//! comes ([`BoardPlan::turn`]). Each side's runs are in that side's own
//! frame, as [`crate::build()`] made them in the side's view and as the
//! programs write them, so each side is cut from above into a field of
//! its own ([`BoardPlan::on_face`]) and [`dc_sim::Solid`] joins the two.
//! Nothing here maps a move: the one mirror is [`dc_project::Turn`]
//! (S30), which made the view and which the solid reads. The design
//! each face is compared with is made in the same view ([`design_on`]).

mod design;
mod picture;
mod report;

pub use design::{design, design_on};
pub use picture::{PICTURE_SOFTWARE, face_heightmap_png, heightmap_png, is_heightmap};
pub use report::{
    GougeGroup, describe, describe_area, describe_duration, describe_face, describe_gouges,
    describe_solid, describe_stock, describe_uncut, face_heading, gouges_by_operation,
};

use dc_geometry::{Point, Point3, Rect};
use dc_project::{Board, Face, Operation, OperationId, Project, Stock, ToolId};
use dc_sim::{CutterShape, Digest, Motion, SimError, SimMove, SimRun, Turn};

use crate::summary::EstimateConfig;
use crate::{EmitOp, Move, MoveKind, RunLabel, Toolpath};

const SECONDS_PER_MINUTE: f64 = 60.0;

/// What a project's runs cut, board by board.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// The stock, then the male board when a run cuts it.
    pub boards: Vec<BoardPlan>,
}

impl Plan {
    /// The plan of `board`, if the project cuts it.
    #[must_use]
    pub fn board(&self, board: Board) -> Option<&BoardPlan> {
        self.boards.iter().find(|b| b.board == board)
    }
}

/// One board and the runs that cut it, in cut order.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardPlan {
    /// Which board.
    pub board: Board,
    /// Its extent along X, mm.
    pub width_mm: f64,
    /// Its extent along Y, mm.
    pub height_mm: f64,
    /// Its thickness, mm.
    pub thickness_mm: f64,
    /// Its runs, in the order the programs cut them.
    pub runs: Vec<PlannedRun>,
    /// For the stock of a two-sided project, where the stock is turned
    /// over: the place in `runs` of the bottom side's first run, which
    /// is how many runs the top side has (all of them when the bottom
    /// cuts nothing). The runs before it are the top's, in project
    /// space; those from it on are the bottom's, in the bottom side's
    /// frame. `None` for a stock with one side and for the male board,
    /// which is never turned over.
    pub turn: Option<usize>,
    /// The stops after operations marked Stop after (stop-after spec,
    /// capability 243), in cut order: where the programs end and the
    /// playback pauses once. Empty for the male board.
    pub stops: Vec<PlanStop>,
}

/// A stop in a board's plan (stop-after spec, capability 243).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStop {
    /// The place in [`BoardPlan::runs`] of the first run after the stop.
    pub at: usize,
    /// The operation the stop is after.
    pub op: OperationId,
    /// Its note; may be empty.
    pub note: String,
}

impl BoardPlan {
    /// Every run as the simulation cuts it, in cut order. For a board
    /// with a [`turn`](Self::turn) the runs are of two frames and are
    /// not to be cut into one field: cut each face's
    /// ([`BoardPlan::face_runs`]) into its own.
    #[must_use]
    pub fn sim_runs(&self) -> Vec<SimRun> {
        self.runs.iter().map(|r| r.sim.clone()).collect()
    }

    /// The faces the board is cut from, in the order they are cut: the
    /// top alone, or the top and then the bottom for a board with a
    /// [`turn`](Self::turn).
    #[must_use]
    pub const fn faces(&self) -> &'static [Face] {
        match self.turn {
            Some(_) => &[Face::Top, Face::Bottom],
            None => &[Face::Top],
        }
    }

    /// The runs that cut `face`, in cut order, each in that side's own
    /// frame: all of them from the top for a board with no turn, and
    /// none from its bottom.
    #[must_use]
    pub fn planned_on(&self, face: Face) -> &[PlannedRun] {
        let turn = self.turn.unwrap_or(self.runs.len()).min(self.runs.len());
        let (top, bottom) = self.runs.split_at(turn);
        match face {
            Face::Top => top,
            Face::Bottom => bottom,
        }
    }

    /// The runs that cut `face` as the simulation cuts them into that
    /// face's field.
    #[must_use]
    pub fn face_runs(&self, face: Face) -> Vec<SimRun> {
        self.planned_on(face)
            .iter()
            .map(|r| r.sim.clone())
            .collect()
    }

    /// The plan of one face of the board: the board with the runs of
    /// `face` alone and no turn, so a run's place in it is the number
    /// that face's field knows the run by ([`dc_sim::Heightfield::cut_by`])
    /// and the facts, the gouges and the report of the face read it as
    /// they read a one-sided board's plan.
    #[must_use]
    pub fn on_face(&self, face: Face) -> Self {
        Self {
            board: self.board,
            width_mm: self.width_mm,
            height_mm: self.height_mm,
            thickness_mm: self.thickness_mm,
            runs: self.planned_on(face).to_vec(),
            turn: None,
            stops: self.stops_on(face),
        }
    }

    /// The stops of `face`, each at its place among that face's runs.
    #[must_use]
    pub fn stops_on(&self, face: Face) -> Vec<PlanStop> {
        let turn = self.turn.unwrap_or(self.runs.len()).min(self.runs.len());
        self.stops
            .iter()
            .filter_map(|stop| match face {
                Face::Top => (stop.at < turn).then(|| stop.clone()),
                Face::Bottom => (stop.at > turn).then(|| PlanStop {
                    at: stop.at - turn,
                    ..stop.clone()
                }),
            })
            .collect()
    }

    /// How many of the first `runs_cut` runs of the board are `face`'s:
    /// what a stop part-way through the job (`--until`) leaves cut in
    /// each face.
    #[must_use]
    pub fn cut_on(&self, face: Face, runs_cut: usize) -> usize {
        let runs_cut = runs_cut.min(self.runs.len());
        let turn = self.turn.unwrap_or(self.runs.len()).min(self.runs.len());
        match face {
            Face::Top => runs_cut.min(turn),
            Face::Bottom => runs_cut.saturating_sub(turn),
        }
    }
}

/// A box on the bottom face of a stock, in the bottom side's frame, as
/// project space has it, and back (the turn is its own inverse): where
/// a place the bottom's comparison found ([`dc_sim::Place::bounds`]) is
/// in the stock as the project draws it.
#[must_use]
pub fn bounds_turned(turn: &dc_project::Turn, bounds: Rect) -> Rect {
    let (a, b) = (turn.point(bounds.min), turn.point(bounds.max));
    Rect {
        min: Point::new(a.x.min(b.x), a.y.min(b.y)),
        max: Point::new(a.x.max(b.x), a.y.max(b.y)),
    }
}

/// One tool run of the plan.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedRun {
    /// Its operation.
    pub op: OperationId,
    /// The operation's place in the project's list.
    pub op_index: usize,
    /// Which of the operation's runs it is.
    pub label: RunLabel,
    /// Its tool.
    pub tool: ToolId,
    /// The side it is cut from, whose frame its moves are in. The top
    /// for every run of a project with one side.
    pub face: Face,
    /// The run as the simulation reads it.
    pub sim: SimRun,
    /// What changes when anything the simulation reads of the run does:
    /// its moves, its cutter, its board's size and, on the bottom, its
    /// side.
    pub key: u64,
}

/// The plan of `project`'s `generated` runs, with the user's `estimate`
/// settings for the moves' times. Runs of disabled operations, and tool
/// runs that cut nothing ([`dc_gcode::written_runs`]), are left out, as
/// the emitter leaves them out (S22: the simulation reads the runs
/// export writes).
///
/// # Errors
///
/// [`SimError::NoThickness`] for a board whose thickness is unset, and
/// [`SimError::NoShape`] for a run whose tool has no shape. Validation
/// refuses both before any run is generated.
///
/// A two-sided project's stock has the top side's runs and then the
/// bottom side's, with [`BoardPlan::turn`] between: the order the
/// programs are run in. Each side's written runs are found apart, as
/// the emitter finds each setup's ([`dc_gcode::written_by_setup`]), so
/// a tool run that cuts nothing is left out of its own side and never
/// joined to the other's.
pub fn plan(
    project: &Project,
    generated: &[EmitOp],
    estimate: &EstimateConfig,
) -> Result<Plan, SimError> {
    let two_sided = project.stock.sides.is_two();
    let setups = dc_gcode::written_by_setup(generated);
    let parts = dc_gcode::stop_parts(generated);
    let mut boards = Vec::new();
    for board in [Board::Female, Board::Male] {
        // The board's setups in the order they are cut, as the emitter
        // divides them: the stock's top, its glue-up, its bottom and the
        // bottom's glue-up; each male board's. A project with one side
        // has its runs all from the top, whatever they say of their
        // face.
        let mut on_board: Vec<Planned<'_>> = Vec::new();
        let mut turn = None;
        // Each stop after an operation, before the first run after it
        // (stop-after spec, capability 243), as the emitter ends a
        // program there.
        let mut stops: Vec<PlanStop> = Vec::new();
        let mut stopped: Vec<(Face, u32)> = Vec::new();
        for (setup, in_setup) in &setups {
            if setup.board != board {
                continue;
            }
            if two_sided && board == Board::Female && setup.face == Face::Bottom && turn.is_none() {
                turn = Some(on_board.len());
            }
            if setup.glued {
                on_board.push(Planned::GlueUp(glue_up(project, setup.face)?));
            }
            if setup.part > 0 && !stopped.contains(&(setup.face, setup.part)) {
                stopped.push((setup.face, setup.part));
                if let Some(op) = dc_gcode::stop_before(generated, &parts, setup.face, setup.part) {
                    stops.push(PlanStop {
                        at: on_board.len(),
                        op: op.id().clone(),
                        note: op.stop_after().map(|s| s.note.clone()).unwrap_or_default(),
                    });
                }
            }
            on_board.extend(in_setup.iter().map(|&run| Planned::Run(run)));
        }
        if two_sided && board == Board::Female && turn.is_none() {
            turn = Some(on_board.len());
        }
        let runs_of: Vec<&EmitOp> = on_board
            .iter()
            .filter_map(|p| match p {
                Planned::Run(run) => Some(*run),
                Planned::GlueUp(_) => None,
            })
            .collect();
        let stock = match board {
            Board::Female => project.stock.clone(),
            Board::Male => match male_stock(project, &runs_of) {
                Some(stock) => stock,
                None => continue,
            },
        };
        let thickness_mm = stock.thickness_mm.ok_or(SimError::NoThickness)?;
        let mut runs = Vec::with_capacity(on_board.len());
        for (place, planned) in on_board.into_iter().enumerate() {
            // The side whose frame the moves are in. A male board is
            // never turned over: its runs are all cut from its top.
            let face = if turn.is_some_and(|turn| place >= turn) {
                Face::Bottom
            } else {
                Face::Top
            };
            let (id, label, tool, sim) = match planned {
                Planned::Run(run) => (
                    run.op.id().clone(),
                    run.label.clone(),
                    run.tool.id.clone(),
                    SimRun {
                        cutter: CutterShape::of(&run.tool)?,
                        moves: sim_moves(&run.toolpath, estimate),
                    },
                ),
                Planned::GlueUp(glue) => (glue.op, RunLabel::GlueUp, glue.tool, glue.sim),
            };
            let mut key = Digest::new();
            key.u64(sim.key());
            key.f64(stock.width_mm);
            key.f64(stock.height_mm);
            key.f64(thickness_mm);
            // A run moved to the other side with the same moves is
            // another cut. The top's key is what it was before sides.
            if face == Face::Bottom {
                key.u64(1);
            }
            runs.push(PlannedRun {
                op_index: project
                    .operations
                    .iter()
                    .position(|op| op.id() == &id)
                    .unwrap_or(usize::MAX),
                op: id,
                label,
                tool,
                face,
                sim,
                key: key.finish(),
            });
        }
        boards.push(BoardPlan {
            board,
            width_mm: stock.width_mm,
            height_mm: stock.height_mm,
            thickness_mm,
            runs,
            turn,
            stops,
        });
    }
    Ok(Plan { boards })
}

/// One place in a board's plan: a written run, or a glue-up.
enum Planned<'a> {
    Run(&'a EmitOp),
    GlueUp(GlueUp),
}

/// A glue-up as the plan holds it: the Inlay's, a run of fill moves
/// round the plug's footprint ([`dc_sim::Motion::Fill`]) with the
/// Inlay's own tool, which never cuts.
struct GlueUp {
    op: OperationId,
    tool: ToolId,
    sim: SimRun,
}

/// The glue-up on `face` of `project`: the plug's footprint of the one
/// enabled Inlay on the model's surface on that side, made in the side's
/// view ([`crate::sides::view`]) as its runs are, the stock solid to its
/// top over it after (S34, capability 212).
///
/// # Errors
///
/// [`SimError::GlueUp`] when the footprint cannot be made: the programs
/// after it are never played over a pocket taken for air.
fn glue_up(project: &Project, face: Face) -> Result<GlueUp, SimError> {
    let refused = |op: &str, reason: String| SimError::GlueUp {
        op: op.to_owned(),
        reason,
    };
    let view = crate::sides::view(project, face).map_err(|e| refused("", e.to_string()))?;
    let inlay = view
        .operations
        .iter()
        .find_map(|o| match o {
            Operation::Inlay(inlay) if inlay.enabled && inlay.surface.is_some() => Some(inlay),
            _ => None,
        })
        .ok_or_else(|| refused("", "no Inlay on the model's surface on its side".to_owned()))?;
    let footprint = dc_cam::carved::male::footprint_of(&view, inlay)
        .map_err(|e| refused(inlay.id.as_str(), e.to_string()))?;
    let tool = project
        .tools
        .iter()
        .find(|t| t.id == inlay.tool)
        .ok_or_else(|| {
            refused(
                inlay.id.as_str(),
                "its tool is not in the project".to_owned(),
            )
        })?;
    let top = view.stock.thickness_mm.ok_or(SimError::NoThickness)?;
    let mut moves = Vec::new();
    for contour in footprint
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
    {
        let flat = contour
            .polyline()
            .with_arcs_flattened(dc_geometry::FLATTEN_TOLERANCE_DEFAULT_MM);
        let points: Vec<Point> = flat.vertices().iter().map(|v| v.point()).collect();
        for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
            moves.push(SimMove {
                motion: dc_sim::Motion::Fill,
                ..SimMove::travel(Point3::new(a.x, a.y, top), Point3::new(b.x, b.y, top), 0.0)
            });
        }
    }
    Ok(GlueUp {
        op: inlay.id.clone(),
        tool: tool.id.clone(),
        sim: SimRun {
            cutter: CutterShape::of(tool)?,
            moves,
        },
    })
}

/// The male board the runs `on_board` cut, as the emitter finds it: the
/// board of the first run's Inlay. `None` when nothing cuts a male.
fn male_stock(project: &Project, on_board: &[&EmitOp]) -> Option<Stock> {
    on_board.iter().find_map(|run| match &run.op {
        Operation::Inlay(inlay) => Some(project.male_stock(inlay)),
        _ => None,
    })
}

/// A toolpath's moves as the simulation reads them. A toolpath's first
/// move has no start of its own: it starts where it ends, and cuts
/// nothing, as phase 3's reference reads it.
#[must_use]
pub fn sim_moves(toolpath: &Toolpath, estimate: &EstimateConfig) -> Vec<SimMove> {
    let mut moves = Vec::with_capacity(toolpath.moves.len());
    let mut from: Option<Point3> = None;
    for mv in &toolpath.moves {
        moves.push(sim_move(from, mv, estimate));
        from = Some(mv.to);
    }
    moves
}

fn sim_move(from: Option<Point3>, mv: &Move, estimate: &EstimateConfig) -> SimMove {
    let start = from.unwrap_or(mv.to);
    let shape = match mv.kind {
        MoveKind::Rapid | MoveKind::Dwell { .. } => SimMove::travel(start, mv.to, 0.0),
        _ if from.is_none() => SimMove::travel(start, mv.to, 0.0),
        MoveKind::Linear => SimMove::cut(start, mv.to, 0.0),
        MoveKind::ArcCw { centre } => SimMove::cut(start, mv.to, 0.0).along(centre, Turn::Cw),
        MoveKind::ArcCcw { centre } => SimMove::cut(start, mv.to, 0.0).along(centre, Turn::Ccw),
    };
    let length_mm = shape.length_mm();
    let seconds = match (mv.kind, shape.motion) {
        (MoveKind::Dwell { seconds }, _) => seconds,
        (MoveKind::Rapid, _) => estimate
            .rapid_mm_min
            .map_or(0.0, |rate| length_mm / rate * SECONDS_PER_MINUTE),
        (_, Motion::Cut) => mv
            .feed_mm_min
            .map_or(0.0, |feed| length_mm / feed * SECONDS_PER_MINUTE),
        (_, Motion::Travel | Motion::Fill) => 0.0,
    };
    let seconds = seconds * estimate.scale_factor;
    SimMove {
        // A time that is no number (a feed of 0, which validation
        // refuses) takes none.
        seconds: if seconds.is_finite() && seconds > 0.0 {
            seconds
        } else {
            0.0
        },
        ..shape
    }
}
