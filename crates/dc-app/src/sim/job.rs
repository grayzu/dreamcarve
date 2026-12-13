// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The simulation as a job (phase 6 functional spec, capabilities 108
//! and 123; `docs/specs/phase-6/design.md`, "Runs in order, and what is
//! reused" and "The worker"): what the shell hands its simulation
//! worker, what comes back, and the bookkeeping that says whether the
//! stock on screen is the current project's.
//!
//! A [`SimJob`] names a snapshot, a board and the settings, and carries
//! the last simulation of that board. [`execute`] plans the snapshot's
//! runs, finds the first whose key differs from the last simulation's,
//! and cuts from the checkpoint before it, so a change to the third of
//! five operations cuts three runs and not five. It is the one place the
//! app runs the simulation's engine, as `generation::execute` is the one
//! place it runs the generators; the shell calls it on a thread of its
//! own. Nothing here is read by a generator or reaches a program (S22).
//!
//! **A stock cut from both sides** (two-sided functional spec,
//! capability 166; `docs/specs/phase-7/two-sided-design.md`, "The stock
//! from both faces") is two fields, one a face. [`Built`] holds the top
//! face's as it holds a one-sided board's, cut by the top side's runs
//! in project space, and the bottom face's beside it ([`Built::bottom`]),
//! cut by the bottom side's runs as they are, in the bottom side's own
//! frame, with its own checkpoints, facts, design and comparison. Each
//! face reuses the last build's by its own runs' keys, so a change to
//! one side cuts that side again and not the other. Nothing is mapped
//! to cut; what reads both faces goes through the one turn
//! ([`Bottom::turn`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use dc_job::sim::{
    CellSpec, Checkpoints, Comparison, Design, Facts, Grid, Heightfield, Outcome, Playback,
    Progress, SimRun, Solid, SolidFacts, Timeline, build, compare, facts,
};
use dc_job::simulate::{BoardPlan, PlanStop, PlannedRun, design, design_on, plan};
use dc_job::{EmitOp, EstimateConfig};
use dc_project::{Board, Face, Project, Turn};

use super::transport::{Speed, Transport};
use crate::generation::SnapshotId;

/// What a simulation is made with: change any and it is made again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimSettings {
    /// The board shown.
    pub board: Board,
    /// How finely it is divided.
    pub spec: CellSpec,
    /// How far above the design the stock stands before it is uncut, mm.
    pub uncut_mm: f64,
    /// How far below what must stay the stock is before it is gouged,
    /// mm (phase 7, capability 152).
    pub gouges_mm: f64,
}

/// One simulation to make.
#[derive(Debug, Clone, PartialEq)]
pub struct SimJob {
    /// The snapshot it is for.
    pub snapshot: SnapshotId,
    /// What to make it with.
    pub settings: SimSettings,
    /// The last simulation of this board, to reuse what still holds.
    pub previous: Option<Arc<Built>>,
}

/// A finished simulation of one board.
///
/// For a stock cut from both sides the fields here are the top face's,
/// and `plan` is the top side's part of the board's plan
/// ([`BoardPlan::on_face`]), so everything that reads a one-sided
/// simulation reads the top side of a two-sided one as it stands; the
/// bottom face is [`Built::bottom`].
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    /// The snapshot it was made for.
    pub snapshot: SnapshotId,
    /// What it was made with.
    pub settings: SimSettings,
    /// The board and its runs, in cut order.
    pub plan: BoardPlan,
    /// The runs as the engine cut them.
    pub runs: Arc<[SimRun]>,
    /// The stock after runs, for playback and the next build.
    pub checkpoints: Checkpoints,
    /// The stock every run leaves.
    pub finished: Arc<Heightfield>,
    /// What the finished stock is like.
    pub facts: Facts,
    /// What the operations' shapes ask for.
    pub design: Arc<Design>,
    /// Where the finished stock stands above it, and where it is cut
    /// below what the design asks to stay: the uncut material and the
    /// gouges.
    pub comparison: Arc<Comparison>,
    /// How many of the runs were cut for this build, of both faces; the
    /// rest were taken from the last one.
    pub runs_cut: usize,
    /// The bottom face of a stock cut from both sides; `None` for a
    /// stock with one side and for the male board.
    pub bottom: Option<Bottom>,
}

/// The bottom face of a stock cut from both sides, as [`Built`] holds
/// the top: in the bottom side's own frame, the stock turned over.
#[derive(Debug, Clone, PartialEq)]
pub struct Bottom {
    /// The turn between the faces: what brings a cell, a point or a box
    /// of this face to project space, and back.
    pub turn: Turn,
    /// The bottom side's part of the board's plan
    /// ([`BoardPlan::on_face`]): a run's place in it is the number this
    /// face's field knows the run by.
    pub plan: BoardPlan,
    /// Its runs as the engine cut them.
    pub runs: Arc<[SimRun]>,
    /// The face after runs.
    pub checkpoints: Checkpoints,
    /// The face every run leaves.
    pub finished: Arc<Heightfield>,
    /// What the finished face is like, measured from the face.
    pub facts: Facts,
    /// What the bottom side's operations ask for, and the models as the
    /// bottom side sees them.
    pub design: Arc<Design>,
    /// The face against its design.
    pub comparison: Arc<Comparison>,
    /// What only both faces say: the open area, the thinnest web, the
    /// volume removed counted once.
    pub solid: SolidFacts,
}

impl Bottom {
    /// The bottom side's job at its end, ready to play.
    #[must_use]
    pub fn playback(&self) -> Playback {
        Playback::at_end(
            Arc::clone(&self.runs),
            self.checkpoints.clone(),
            Arc::clone(&self.finished),
        )
    }
}

impl Built {
    /// The job at its end, ready to play: the top side's, for a stock
    /// cut from both ([`Built::transport`] plays both).
    #[must_use]
    pub fn playback(&self) -> Playback {
        Playback::at_end(
            Arc::clone(&self.runs),
            self.checkpoints.clone(),
            Arc::clone(&self.finished),
        )
    }

    /// The whole job at its end, ready to play at `speed`: one clock
    /// over the top side's playback and, for a stock cut from both
    /// sides, the bottom's after it.
    #[must_use]
    pub fn transport(&self, speed: Speed) -> Transport {
        let transport = match &self.bottom {
            Some(bottom) => Transport::of_two(self.playback(), bottom.playback(), speed),
            None => Transport::new(self.playback(), speed),
        };
        transport
            .with_stop(self.glue_up_s())
            .with_pauses(self.stops().into_iter().map(|(s, _)| s).collect())
    }

    /// The stops after operations marked Stop after (stop-after spec,
    /// capability 243), in cut order, each with when it comes, seconds
    /// into the job: the start of the first run after it, on the top
    /// side's clock or after the turn on the bottom's.
    #[must_use]
    pub fn stops(&self) -> Vec<(f64, PlanStop)> {
        let at = |plan: &BoardPlan, runs: &[SimRun], offset_s: f64| {
            let timeline = dc_job::sim::Timeline::of(runs);
            plan.stops
                .iter()
                .filter_map(|stop| {
                    let (start_s, _) = timeline.run_span_s(stop.at)?;
                    Some((offset_s + start_s, stop.clone()))
                })
                .collect::<Vec<_>>()
        };
        let mut stops = at(&self.plan, &self.runs, 0.0);
        if let Some(bottom) = &self.bottom {
            let turn_s = dc_job::sim::Timeline::of(&self.runs).total_s();
            stops.extend(at(&bottom.plan, &bottom.runs, turn_s));
        }
        stops
    }

    /// When the plug is glued in, seconds into the job: the start of the
    /// glue-up's run (carved-inlay addendum, capability 212), on the top
    /// side's clock or after the turn on the bottom's. `None` with no
    /// glue-up.
    #[must_use]
    pub fn glue_up_s(&self) -> Option<f64> {
        let at = |plan: &BoardPlan, runs: &[SimRun]| {
            let k = plan
                .runs
                .iter()
                .position(|r| r.label == dc_job::RunLabel::GlueUp)?;
            dc_job::sim::Timeline::of(runs)
                .run_span_s(k)
                .map(|span| span.0)
        };
        at(&self.plan, &self.runs).or_else(|| {
            let bottom = self.bottom.as_ref()?;
            let turn_s = dc_job::sim::Timeline::of(&self.runs).total_s();
            at(&bottom.plan, &bottom.runs).map(|s| turn_s + s)
        })
    }

    /// Where the stock is turned over, as a run's place in the whole
    /// job: how many runs the top side has. `None` for a stock with one
    /// side.
    #[must_use]
    pub fn turn_run(&self) -> Option<usize> {
        self.bottom.as_ref().map(|_| self.plan.runs.len())
    }

    /// How many runs the whole job has, of both sides.
    #[must_use]
    pub fn run_count(&self) -> usize {
        self.plan.runs.len() + self.bottom.as_ref().map_or(0, |b| b.plan.runs.len())
    }

    /// Run `run` of the whole job, the top side's runs and then the
    /// bottom's: the side it cuts from, what the plan says of it, and
    /// its moves, which are in that side's own frame.
    #[must_use]
    pub fn run(&self, run: usize) -> Option<(Face, &PlannedRun, &SimRun)> {
        let top = self.plan.runs.len();
        if run < top {
            return Some((Face::Top, self.plan.runs.get(run)?, self.runs.get(run)?));
        }
        let bottom = self.bottom.as_ref()?;
        Some((
            Face::Bottom,
            bottom.plan.runs.get(run - top)?,
            bottom.runs.get(run - top)?,
        ))
    }

    /// Every run of the whole job with its side, in cut order.
    pub fn planned(&self) -> impl Iterator<Item = (Face, &PlannedRun)> {
        let bottom = self.bottom.iter().flat_map(|b| b.plan.runs.iter());
        self.plan
            .runs
            .iter()
            .map(|run| (Face::Top, run))
            .chain(bottom.map(|run| (Face::Bottom, run)))
    }

    /// How long the whole job takes, seconds: both sides'.
    #[must_use]
    pub fn total_s(&self) -> f64 {
        let top_s = Timeline::of(&self.runs).total_s();
        match &self.bottom {
            Some(bottom) => top_s + Timeline::of(&bottom.runs).total_s(),
            None => top_s,
        }
    }
}

/// What a job came to.
#[derive(Debug, Clone, PartialEq)]
pub enum SimResult {
    /// The simulation.
    Built(Arc<Built>),
    /// It was told to stop.
    Stopped {
        /// The snapshot it was for.
        snapshot: SnapshotId,
    },
    /// It could not be made: the project cuts no such board, or the
    /// grid or a tool was refused.
    Failed {
        /// The snapshot it was for.
        snapshot: SnapshotId,
        /// Why, as the engine says it.
        reason: String,
    },
}

impl SimResult {
    /// The snapshot the job was for.
    #[must_use]
    pub fn snapshot(&self) -> SnapshotId {
        match self {
            Self::Built(built) => built.snapshot,
            Self::Stopped { snapshot } | Self::Failed { snapshot, .. } => *snapshot,
        }
    }
}

/// One face about to be cut: its runs, what still holds of the last
/// build of it, and the stock to cut on from.
struct Start {
    runs: Arc<[SimRun]>,
    checkpoints: Checkpoints,
    /// The runs taken from the last build.
    from: usize,
    stock: Heightfield,
}

impl Start {
    /// The moves still to cut.
    fn moves(&self) -> usize {
        self.runs
            .iter()
            .skip(self.from)
            .map(|run| run.moves.len())
            .sum()
    }
}

/// Where the cutting of the face whose plan is `face` starts on `grid`.
/// `last` is the last simulation's plan and checkpoints of the same
/// face, when its field was on the same grid of the same board: the
/// runs before the first whose key differs are taken from it.
///
/// # Errors
///
/// The engine's reason, when it has no stock of that grid.
fn start(
    face: &BoardPlan,
    grid: Grid,
    last: Option<(&BoardPlan, &Checkpoints)>,
) -> Result<Start, String> {
    let runs: Arc<[SimRun]> = face.sim_runs().into();
    let same = last.map_or(0, |(plan, _)| {
        plan.runs
            .iter()
            .zip(&face.runs)
            .take_while(|(a, b)| a.key == b.key)
            .count()
    });
    let mut checkpoints = Checkpoints::default();
    let mut base = None;
    if let Some((_, kept)) = last
        && let Some((cut, field)) = kept.at_or_before(same)
    {
        for k in 0..=cut {
            if let Some(kept) = kept.get(k) {
                checkpoints.keep_shared(k, Arc::clone(kept));
            }
        }
        base = Some((cut, Arc::clone(field)));
    }
    let (from, stock) = match base {
        Some((cut, field)) => (cut, (*field).clone()),
        None => (
            0,
            Heightfield::uncut(grid, face.thickness_mm).map_err(|error| error.to_string())?,
        ),
    };
    Ok(Start {
        runs,
        checkpoints,
        from,
        stock,
    })
}

/// A face cut.
struct Cut {
    runs: Arc<[SimRun]>,
    checkpoints: Checkpoints,
    finished: Arc<Heightfield>,
    /// How many of its runs were cut, not taken from the last build.
    runs_cut: usize,
}

/// Cuts a face from where `start` has it. `Ok(None)` when told to stop.
///
/// # Errors
///
/// The engine's reason, when a run's tool is refused.
fn cut(start: Start, keep_going: &mut dyn FnMut(Progress) -> bool) -> Result<Option<Cut>, String> {
    let Start {
        runs,
        mut checkpoints,
        from,
        stock,
    } = start;
    let finished = match build(
        stock,
        &runs,
        from,
        &mut |cut, field| {
            if checkpoints.get(cut).is_none() {
                checkpoints.keep(cut, field);
            }
        },
        keep_going,
    ) {
        Ok(Outcome::Finished(field)) => Arc::new(field),
        Ok(Outcome::Stopped) => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    Ok(Some(Cut {
        runs_cut: runs.len() - from.min(runs.len()),
        runs,
        checkpoints,
        finished,
    }))
}

/// Makes the simulation `job` asks for, of `project`'s `generated` runs,
/// with the user's `estimate` settings for the moves' times.
/// `keep_going` is asked between chunks of work with the progress;
/// `false` stops it. Pure; the shell calls it on its simulation thread.
#[must_use]
pub fn execute(
    project: &Project,
    generated: &[EmitOp],
    job: &SimJob,
    estimate: &EstimateConfig,
    keep_going: &mut dyn FnMut(Progress) -> bool,
) -> SimResult {
    let snapshot = job.snapshot;
    let failed = |reason: String| SimResult::Failed { snapshot, reason };
    let plan = match plan(project, generated, estimate) {
        Ok(plan) => plan,
        Err(error) => return failed(error.to_string()),
    };
    let Some(board) = plan.board(job.settings.board) else {
        return failed(format!(
            "the project cuts no {} board",
            job.settings.board.as_str()
        ));
    };
    let grid = match Grid::of(board.width_mm, board.height_mm, job.settings.spec) {
        Ok(grid) => grid,
        Err(error) => return failed(error.to_string()),
    };
    // A stock cut from both sides is two fields, one a face, each cut
    // by its own side's runs in its own side's frame: the bottom side's
    // runs are never cut into the top face.
    let turn = match board.turn.map(|_| Turn::of(project)) {
        Some(Ok(turn)) => Some(turn),
        Some(Err(error)) => return failed(error.to_string()),
        None => None,
    };
    let top_plan = if turn.is_some() {
        board.on_face(Face::Top)
    } else {
        board.clone()
    };
    let bottom_plan = turn.map(|turn| (turn, board.on_face(Face::Bottom)));

    // What still holds of the last simulation: of each face, the runs
    // before the first whose key differs, on the same grid of the same
    // board.
    let reusable = job.previous.as_deref().filter(|last| {
        *last.finished.grid() == grid
            && (last.finished.top_z_mm() - board.thickness_mm).abs() <= 0.0
            && last.settings.board == job.settings.board
    });
    let top = match start(
        &top_plan,
        grid,
        reusable.map(|last| (&last.plan, &last.checkpoints)),
    ) {
        Ok(start) => start,
        Err(reason) => return failed(reason),
    };
    let under = match &bottom_plan {
        Some((_, face)) => {
            let last = reusable
                .and_then(|last| last.bottom.as_ref())
                .map(|last| (&last.plan, &last.checkpoints));
            match start(face, grid, last) {
                Ok(start) => Some(start),
                Err(reason) => return failed(reason),
            }
        }
        None => None,
    };
    // The progress is of both faces' moves together; with one face it
    // is the engine's own, untouched.
    let (top_runs, top_moves) = (top.runs.len(), top.moves());
    let under_moves = under.as_ref().map_or(0, Start::moves);
    let top = match cut(top, &mut |progress| {
        keep_going(Progress {
            moves: progress.moves + under_moves,
            ..progress
        })
    }) {
        Ok(Some(cut)) => cut,
        Ok(None) => return SimResult::Stopped { snapshot },
        Err(reason) => return failed(reason),
    };
    let under = match under {
        Some(start) => match cut(start, &mut |progress| {
            keep_going(Progress {
                run: progress.run + top_runs,
                moves_done: progress.moves_done + top_moves,
                moves: progress.moves + top_moves,
            })
        }) {
            Ok(Some(cut)) => Some(cut),
            Ok(None) => return SimResult::Stopped { snapshot },
            Err(reason) => return failed(reason),
        },
        None => None,
    };

    let found = facts(&top.finished, &top.runs);
    let asked = design(project, board, generated, grid);
    let compared = compare(
        &top.finished,
        &asked,
        job.settings.uncut_mm,
        job.settings.gouges_mm,
    );
    let mut runs_cut = top.runs_cut;
    let bottom = match (bottom_plan, under) {
        (Some((turn, plan)), Some(under)) => {
            let solid = match Solid::new(&top.finished, &under.finished, &turn) {
                Ok(solid) => solid.facts(),
                Err(error) => return failed(error.to_string()),
            };
            let asked = design_on(project, board, generated, grid, Face::Bottom);
            let compared = compare(
                &under.finished,
                &asked,
                job.settings.uncut_mm,
                job.settings.gouges_mm,
            );
            runs_cut += under.runs_cut;
            Some(Bottom {
                turn,
                plan,
                facts: facts(&under.finished, &under.runs),
                runs: under.runs,
                checkpoints: under.checkpoints,
                finished: under.finished,
                design: Arc::new(asked),
                comparison: Arc::new(compared),
                solid,
            })
        }
        _ => None,
    };
    SimResult::Built(Arc::new(Built {
        snapshot,
        settings: job.settings,
        plan: top_plan,
        runs_cut,
        runs: top.runs,
        checkpoints: top.checkpoints,
        finished: top.finished,
        facts: found,
        design: Arc::new(asked),
        comparison: Arc::new(compared),
        bottom,
    }))
}

/// Where a board's simulation stands for the current snapshot.
#[derive(Debug, Clone, PartialEq)]
pub enum SimState {
    /// Nothing has been simulated and nothing is under way.
    Empty,
    /// One is being made; the progress once the first chunk is in.
    Building(Option<Progress>),
    /// What is shown is the current snapshot's, made with these
    /// settings.
    Current,
    /// What is shown is an earlier snapshot's, or other settings'.
    Stale,
    /// The last build was stopped, and nothing since has changed.
    Stopped,
    /// The last build could not be made.
    Failed(String),
}

/// The simulations the app holds: the last made of each board, and what
/// is under way.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Simulation {
    built: BTreeMap<Board, Arc<Built>>,
    /// The job handed out and not yet answered.
    in_flight: Option<(SnapshotId, SimSettings)>,
    progress: Option<Progress>,
    /// What Stop held: not made again until it changes or the user asks.
    stopped: Option<(SnapshotId, SimSettings)>,
    failed: Option<(SnapshotId, SimSettings, String)>,
}

impl Simulation {
    /// The last simulation made of `board`, current or not.
    #[must_use]
    pub fn built(&self, board: Board) -> Option<&Arc<Built>> {
        self.built.get(&board)
    }

    /// Whether the last simulation of the settings' board is `snapshot`'s
    /// and made with `settings`.
    #[must_use]
    pub fn is_current(&self, snapshot: SnapshotId, settings: SimSettings) -> bool {
        self.built(settings.board)
            .is_some_and(|built| built.snapshot == snapshot && built.settings == settings)
    }

    /// Where the simulation of `settings` stands for `snapshot`.
    #[must_use]
    pub fn state(&self, snapshot: SnapshotId, settings: SimSettings) -> SimState {
        if self.is_current(snapshot, settings) {
            return SimState::Current;
        }
        if self.in_flight == Some((snapshot, settings)) {
            return SimState::Building(self.progress);
        }
        if self.stopped == Some((snapshot, settings)) {
            return SimState::Stopped;
        }
        if let Some((at, with, reason)) = &self.failed
            && (*at, *with) == (snapshot, settings)
        {
            return SimState::Failed(reason.clone());
        }
        if self.built(settings.board).is_some() {
            SimState::Stale
        } else {
            SimState::Empty
        }
    }

    /// Whether a job is out and not yet answered.
    #[must_use]
    pub const fn busy(&self) -> bool {
        self.in_flight.is_some()
    }

    /// The job to hand the worker for `snapshot` with `settings`, when
    /// one is wanted: none is out, the current one is not made yet, and
    /// it was neither stopped nor refused. A job out for another snapshot
    /// or other settings is to be told to stop ([`Self::wants_stop`]).
    pub fn next_job(&mut self, snapshot: SnapshotId, settings: SimSettings) -> Option<SimJob> {
        if self.is_current(snapshot, settings)
            || self.in_flight.is_some()
            || self.stopped == Some((snapshot, settings))
            || self
                .failed
                .as_ref()
                .is_some_and(|(at, with, _)| (*at, *with) == (snapshot, settings))
        {
            return None;
        }
        self.in_flight = Some((snapshot, settings));
        self.progress = None;
        Some(SimJob {
            snapshot,
            settings,
            previous: self.built(settings.board).cloned(),
        })
    }

    /// Whether the worker should be told to stop the job that is out:
    /// it is no longer the one wanted, or the user's Stop holds it.
    #[must_use]
    pub fn wants_stop(&self, snapshot: SnapshotId, settings: SimSettings) -> bool {
        self.in_flight
            .is_some_and(|out| out != (snapshot, settings) || self.stopped == Some(out))
    }

    /// Notes the progress of the job that is out.
    pub fn progressed(&mut self, progress: Progress) {
        if self.in_flight.is_some() {
            self.progress = Some(progress);
        }
    }

    /// Takes a job's result. A simulation is kept, to show until a
    /// newer one lands and to reuse; whether it is the current one is
    /// [`Simulation::state`]'s to say. Returns whether anything shown
    /// changed.
    pub fn accept(&mut self, result: SimResult) -> bool {
        let Some((snapshot, settings)) = self.in_flight.take() else {
            return false;
        };
        self.progress = None;
        match result {
            SimResult::Built(built) => {
                self.built.insert(built.settings.board, built);
                true
            }
            // Held only when the user's Stop asked for it
            // ([`Simulation::stop`]): a job stopped because a newer one
            // was wanted is made again when its turn comes back.
            SimResult::Stopped { .. } => true,
            SimResult::Failed { reason, .. } => {
                self.failed = Some((snapshot, settings, reason));
                true
            }
        }
    }

    /// Stop: the job out is to be stopped by the shell, and its
    /// snapshot and settings are held until they change or
    /// [`Simulation::again`].
    pub fn stop(&mut self) {
        if let Some(out) = self.in_flight {
            self.stopped = Some(out);
        }
    }

    /// Simulate again: what Stop held, or what was refused, may be made.
    pub fn again(&mut self) {
        self.stopped = None;
        self.failed = None;
    }

    /// Forgets everything: another project was opened.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}
