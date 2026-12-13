// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The playback transport (phase 6 functional spec, capability 113):
//! play and pause, a place the scrubber asks for, and a speed, over a
//! [`Playback`]. The window calls [`Transport::frame`] once a frame with
//! the time since the last; everything else is here, with no window.
//!
//! A frame cuts at most [`FRAME_CELLS`] cells' worth of moves, so on a
//! job too heavy to keep up the transport's clock slows and the window
//! does not: the guard is a count of work, never a time.
//!
//! **A stock cut from both sides** (two-sided functional spec,
//! capability 166; `docs/specs/phase-7/two-sided-design.md`, "The stock
//! from both faces", Playback) has a playback a side and one clock over
//! the two ([`Transport::of_two`]). Before the **turn**, the top side's
//! length, the top plays and the bottom face is uncut; from it on the
//! top is finished and the bottom plays at the clock's time less the
//! turn. A place asked for before the turn puts the bottom face back
//! uncut, exactly, whatever was played of it. Playing stops once at the
//! turn, on the marker *Turn the stock over*, and Play goes on. A step
//! stops at the turn too: it moves within the side the clock is in.
//!
//! **The glue-up** (carved-inlay addendum, capability 212): a job with
//! an Inlay on the model's surface stops once where the plug is glued
//! in ([`Transport::with_stop`]), as it stops at the turn, and Play goes
//! on from there with the flush-up.
//!
//! **The side and the clock.** The clock says which side it is in
//! ([`Transport::side`]): the top before the turn, the bottom after it,
//! and neither at the turn and at the job's end, which are both sides'
//! moments (the stock as the top side leaves it, and as the bottom
//! does). The window's side switch follows that, and a press of the
//! switch is a seek ([`Transport::show_side`]): Top to the turn, Bottom
//! to the end, unless the clock is already in that side's part.

use dc_job::sim::{CellRect, Heightfield, Playback, Pose};
use dc_project::Face;

/// Times closer than this, seconds, are the same moment.
const SAME_S: f64 = 1e-9;

/// The cells a frame may test: about two million, a few milliseconds.
pub const FRAME_CELLS: u64 = 1 << 21;

/// How long a job should take to play at the speed it opens with,
/// seconds.
pub const OPENING_PLAY_S: f64 = 30.0;

/// How fast playback runs, as a multiple of the programmed feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Speed {
    /// The feed itself.
    X1,
    /// Five times.
    X5,
    /// Twenty-five times.
    #[default]
    X25,
    /// A hundred times.
    X100,
    /// Five hundred times.
    X500,
}

impl Speed {
    /// Every speed, slowest first.
    pub const ALL: [Self; 5] = [Self::X1, Self::X5, Self::X25, Self::X100, Self::X500];

    /// The multiple.
    #[must_use]
    pub const fn factor(self) -> f64 {
        match self {
            Self::X1 => 1.0,
            Self::X5 => 5.0,
            Self::X25 => 25.0,
            Self::X100 => 100.0,
            Self::X500 => 500.0,
        }
    }

    /// The multiple as a whole number: what `gui.toml` keeps.
    #[must_use]
    pub const fn multiple(self) -> u32 {
        match self {
            Self::X1 => 1,
            Self::X5 => 5,
            Self::X25 => 25,
            Self::X100 => 100,
            Self::X500 => 500,
        }
    }

    /// The speed of `multiple`, if it is one of the five.
    #[must_use]
    pub fn of_multiple(multiple: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.multiple() == multiple)
    }

    /// As the button shows it: `25×`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::X1 => "1×",
            Self::X5 => "5×",
            Self::X25 => "25×",
            Self::X100 => "100×",
            Self::X500 => "500×",
        }
    }

    /// The next speed up, or this one at the top.
    #[must_use]
    pub fn faster(self) -> Self {
        Self::ALL
            .into_iter()
            .find(|speed| *speed > self)
            .unwrap_or(self)
    }

    /// The next speed down, or this one at the bottom.
    #[must_use]
    pub fn slower(self) -> Self {
        Self::ALL
            .into_iter()
            .rev()
            .find(|speed| *speed < self)
            .unwrap_or(self)
    }

    /// The speed that plays a job `total_s` long in nearest to
    /// [`OPENING_PLAY_S`], by ratio: what a job opens at.
    #[must_use]
    pub fn opening(total_s: f64) -> Self {
        let wanted = (total_s / OPENING_PLAY_S).max(f64::MIN_POSITIVE);
        let mut best = Self::X1;
        for speed in Self::ALL {
            let off = |s: Self| (s.factor() / wanted).ln().abs();
            if off(speed) < off(best) {
                best = speed;
            }
        }
        best
    }
}

/// A job being played, paused or scrubbed.
#[derive(Debug, Clone)]
pub struct Transport {
    /// The job's playback: the top side's, for a stock cut from both.
    playback: Playback,
    /// The bottom side's playback, which plays after the top's.
    bottom: Option<Playback>,
    playing: bool,
    speed: Speed,
    /// A place asked for and not yet reached, seconds into the job.
    wanted_s: Option<f64>,
    /// Where playing stops once on its way past, seconds into the job:
    /// the glue-up.
    stop_s: Option<f64>,
    /// The stops after operations marked Stop after, seconds into the
    /// job, in order (stop-after spec, capability 243): playing stops
    /// once at each on its way past, as at the glue-up.
    pauses_s: Vec<f64>,
}

impl Transport {
    /// `playback`, paused where it is, at `speed`.
    #[must_use]
    pub const fn new(playback: Playback, speed: Speed) -> Self {
        Self {
            playback,
            bottom: None,
            playing: false,
            speed,
            wanted_s: None,
            stop_s: None,
            pauses_s: Vec::new(),
        }
    }

    /// The two sides of a stock cut from both, paused where they are, at
    /// `speed`: `top` plays first, then `bottom` (module docs). Both at
    /// their ends is the job's end.
    #[must_use]
    pub const fn of_two(top: Playback, bottom: Playback, speed: Speed) -> Self {
        Self {
            playback: top,
            bottom: Some(bottom),
            playing: false,
            speed,
            wanted_s: None,
            stop_s: None,
            pauses_s: Vec::new(),
        }
    }

    /// The transport with a stop at `stop_s` seconds into the job (the
    /// glue-up), where playing stops once on its way past.
    #[must_use]
    pub const fn with_stop(mut self, stop_s: Option<f64>) -> Self {
        self.stop_s = stop_s;
        self
    }

    /// The transport with the stops after operations at `pauses_s`
    /// seconds into the job, where playing stops once on its way past
    /// each.
    #[must_use]
    pub fn with_pauses(mut self, pauses_s: Vec<f64>) -> Self {
        self.pauses_s = pauses_s;
        self
    }

    /// The stops after operations, seconds into the job.
    #[must_use]
    pub fn pauses_s(&self) -> &[f64] {
        &self.pauses_s
    }

    /// Which stop after an operation the clock stands on, with no other
    /// place asked for: its place in [`Transport::pauses_s`].
    #[must_use]
    pub fn at_pause(&self) -> Option<usize> {
        if self.wanted_s.is_some() {
            return None;
        }
        let now_s = self.time_s();
        self.pauses_s
            .iter()
            .position(|&pause_s| (now_s - pause_s).abs() <= SAME_S)
    }

    /// The stop, seconds into the job.
    #[must_use]
    pub const fn stop_s(&self) -> Option<f64> {
        self.stop_s
    }

    /// Whether the clock stands on the stop, with no other place asked
    /// for: the glue-up shown, its instruction with it.
    #[must_use]
    pub fn at_stop(&self) -> bool {
        self.wanted_s.is_none()
            && self
                .stop_s
                .is_some_and(|stop_s| (self.time_s() - stop_s).abs() <= SAME_S)
    }

    /// Whether it is playing.
    #[must_use]
    pub const fn playing(&self) -> bool {
        self.playing
    }

    /// The speed.
    #[must_use]
    pub const fn speed(&self) -> Speed {
        self.speed
    }

    /// Sets the speed.
    pub fn set_speed(&mut self, speed: Speed) {
        self.speed = speed;
    }

    /// The job's length, seconds: both sides', for a stock cut from
    /// both.
    #[must_use]
    pub fn total_s(&self) -> f64 {
        let top_s = self.playback.timeline().total_s();
        match &self.bottom {
            Some(bottom) => top_s + bottom.timeline().total_s(),
            None => top_s,
        }
    }

    /// The time into the job the stock is shown at, seconds.
    #[must_use]
    pub fn time_s(&self) -> f64 {
        match &self.bottom {
            // The bottom is at its start until the top is finished.
            Some(bottom) => self.playback.time_s() + bottom.time_s(),
            None => self.playback.time_s(),
        }
    }

    /// When the stock is turned over, seconds into the job: the top
    /// side's length. `None` for a job of one side.
    #[must_use]
    pub fn turn_s(&self) -> Option<f64> {
        self.bottom
            .as_ref()
            .map(|_| self.playback.timeline().total_s())
    }

    /// Whether the clock stands on the turn: the top side finished, the
    /// bottom not begun, and no other place asked for.
    #[must_use]
    pub fn at_turn(&self) -> bool {
        self.wanted_s.is_none()
            && self.bottom.as_ref().is_some_and(|bottom| {
                self.playback.is_finished() && bottom.is_at_start() && !bottom.is_finished()
            })
    }

    /// Whether the whole job is played: both sides at their ends.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.playback.is_finished() && self.bottom.as_ref().is_none_or(Playback::is_finished)
    }

    /// The side the clock is in (module docs, "The side and the
    /// clock"), by the time the scrubber shows: the top before the turn,
    /// the bottom after it. `None` at the turn and at the job's end,
    /// and always for a job of one side.
    #[must_use]
    pub fn side(&self) -> Option<Face> {
        let turn_s = self.turn_s()?;
        let shown_s = self.shown_s();
        if shown_s < turn_s - SAME_S {
            Some(Face::Top)
        } else if shown_s > turn_s + SAME_S && shown_s < self.total_s() - SAME_S {
            Some(Face::Bottom)
        } else {
            None
        }
    }

    /// A press of the side switch: shows the stock as side `face`
    /// leaves it, unless the clock is in that side's part already. Top
    /// is the turn, asked for from anywhere after it; Bottom is the
    /// job's end, asked for from anywhere before the turn. Nothing for
    /// a job of one side.
    pub fn show_side(&mut self, face: Face) {
        let Some(turn_s) = self.turn_s() else {
            return;
        };
        let shown_s = self.shown_s();
        match face {
            Face::Top if shown_s > turn_s + SAME_S => self.scrub(turn_s),
            Face::Bottom if shown_s < turn_s - SAME_S => self.scrub(self.total_s()),
            Face::Top | Face::Bottom => {}
        }
    }

    /// How many runs the job has, of both sides.
    #[must_use]
    pub fn runs(&self) -> usize {
        self.playback.timeline().runs() + self.bottom.as_ref().map_or(0, |b| b.timeline().runs())
    }

    /// When run `run` of the whole job starts and ends on the clock,
    /// seconds: the bottom side's runs are after the turn. `None` for a
    /// run the job does not have.
    #[must_use]
    pub fn run_span_s(&self, run: usize) -> Option<(f64, f64)> {
        let top = self.playback.timeline();
        if run < top.runs() {
            return top.run_span_s(run);
        }
        let (from, to) = self
            .bottom
            .as_ref()?
            .timeline()
            .run_span_s(run - top.runs())?;
        Some((top.total_s() + from, top.total_s() + to))
    }

    /// The run the clock is on, as its place in the whole job, and
    /// whether it stands between two runs, at the start of that one. At
    /// the job's end the run is the count of runs.
    #[must_use]
    pub fn place(&self) -> (usize, bool) {
        let between = |playback: &Playback| {
            let cursor = playback.cursor();
            (cursor.run, cursor.mv == 0 && cursor.fraction <= 0.0)
        };
        match &self.bottom {
            Some(bottom) if self.playback.is_finished() => {
                let (run, at_start) = between(bottom);
                (self.playback.timeline().runs() + run, at_start)
            }
            _ => between(&self.playback),
        }
    }

    /// The time the scrubber shows: the place asked for while it is
    /// still being reached, else the time shown.
    #[must_use]
    pub fn shown_s(&self) -> f64 {
        self.wanted_s.unwrap_or_else(|| self.time_s())
    }

    /// The job as it is played.
    #[must_use]
    pub const fn playback(&self) -> &Playback {
        &self.playback
    }

    /// The stock as it is shown: its top face, for a stock cut from
    /// both sides.
    #[must_use]
    pub const fn field(&self) -> &Heightfield {
        self.playback.field()
    }

    /// The bottom face as it is shown, in the bottom side's own frame;
    /// `None` for a job of one side.
    #[must_use]
    pub fn under(&self) -> Option<&Heightfield> {
        self.bottom.as_ref().map(Playback::field)
    }

    /// Where the tool is, when it is drawn: its run as the run's place
    /// in the whole job, and its tip in the frame of the side it cuts
    /// from ([`Transport::pose_face`]).
    #[must_use]
    pub fn pose(&self) -> Option<Pose> {
        match &self.bottom {
            Some(bottom) if self.playback.is_finished() => bottom.pose().map(|pose| Pose {
                run: pose.run + self.playback.timeline().runs(),
                ..pose
            }),
            _ => self.playback.pose(),
        }
    }

    /// The side whose frame [`Transport::pose`] is in: the bottom once
    /// the bottom side has begun, else the top.
    #[must_use]
    pub fn pose_face(&self) -> Face {
        match &self.bottom {
            Some(bottom) if self.playback.is_finished() && !bottom.is_at_start() => Face::Bottom,
            _ => Face::Top,
        }
    }

    /// The cells that changed since the last call: the top face's, for
    /// a stock cut from both sides.
    pub fn take_dirty(&mut self) -> Option<CellRect> {
        self.playback.take_dirty()
    }

    /// The cells of the bottom face that changed since the last call,
    /// as that face's own cells.
    pub fn take_under_dirty(&mut self) -> Option<CellRect> {
        self.bottom.as_mut().and_then(Playback::take_dirty)
    }

    /// Play: from the start when the job is at its end. The end is the
    /// job's last moment, whether or not the rapids that take no time
    /// after the last cut have been passed: a step forward to the last
    /// cutting move leaves the job there, and Play would otherwise end
    /// at once.
    pub fn play(&mut self) {
        let at_end = self.is_finished() || self.time_s() >= self.total_s();
        if at_end && self.wanted_s.is_none() {
            self.wanted_s = Some(0.0);
        }
        self.playing = true;
    }

    /// Pause.
    pub fn pause(&mut self) {
        self.playing = false;
    }

    /// Play when paused, pause when playing.
    pub fn toggle(&mut self) {
        if self.playing {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Asks for the stock as it is `t_s` seconds into the job: a drag of
    /// the scrubber. Playing stops.
    pub fn scrub(&mut self, t_s: f64) {
        self.playing = false;
        self.wanted_s = Some(t_s.clamp(0.0, self.total_s()));
    }

    /// Shows the stock as run `run` leaves it. Playing stops.
    pub fn to_run_end(&mut self, run: usize) {
        self.playing = false;
        self.wanted_s = None;
        let top_runs = self.playback.timeline().runs();
        match self.bottom.as_mut() {
            // A run of the bottom side: the top whole, then the bottom
            // to that run's end.
            Some(bottom) if run >= top_runs => {
                self.playback.seek(f64::INFINITY, u64::MAX);
                bottom.to_run_end(run - top_runs);
            }
            // A run of the top side: the bottom uncut.
            Some(bottom) => {
                bottom.seek(0.0, u64::MAX);
                self.playback.to_run_end(run);
            }
            None => self.playback.to_run_end(run),
        }
    }

    /// Steps `n` cutting moves on, or back. Playing stops. In a job of
    /// two sides a step is within the side the clock is in, so stepping
    /// stops at the turn, and the next step crosses it.
    pub fn step_moves(&mut self, n: i64) {
        self.playing = false;
        self.wanted_s = None;
        match self.bottom.as_mut() {
            Some(bottom) if self.playback.is_finished() && (n > 0 || !bottom.is_at_start()) => {
                bottom.step_moves(n);
            }
            Some(bottom) => {
                bottom.seek(0.0, u64::MAX);
                self.playback.step_moves(n);
            }
            None => self.playback.step_moves(n),
        }
    }

    /// Moves toward `t_s` seconds into the job, cutting at most
    /// `budget_cells` cells a side, and returns the time reached. Before
    /// the turn the bottom face is put back uncut and the top sought;
    /// from the turn on the top is finished first, then the bottom
    /// sought.
    fn seek(&mut self, t_s: f64, budget_cells: u64) -> f64 {
        // The job's end is both playbacks' ends, whatever the sum of
        // their lengths rounds to.
        let to_end = t_s >= self.total_s();
        let Some(bottom) = self.bottom.as_mut() else {
            return self.playback.seek(t_s, budget_cells);
        };
        let turn_s = self.playback.timeline().total_s();
        if t_s < turn_s {
            bottom.seek(0.0, u64::MAX);
            return self.playback.seek(t_s, budget_cells);
        }
        if !self.playback.is_finished() {
            self.playback.seek(turn_s, budget_cells);
            if !self.playback.is_finished() {
                return self.playback.time_s();
            }
        }
        let rest_s = if to_end { f64::INFINITY } else { t_s - turn_s };
        turn_s + bottom.seek(rest_s, budget_cells)
    }

    /// One frame, `dt_s` seconds after the last: moves toward the place
    /// asked for, or on by the time passed at the speed while playing,
    /// cutting at most [`FRAME_CELLS`] cells. Returns whether another
    /// frame is wanted: it is still playing, or a place asked for is not
    /// reached.
    pub fn frame(&mut self, dt_s: f64) -> bool {
        let dt_s = if dt_s.is_finite() {
            dt_s.clamp(0.0, 0.1)
        } else {
            0.0
        };
        if let Some(wanted) = self.wanted_s {
            let reached = self.seek(wanted, FRAME_CELLS);
            // A seek back restores first and may stop short; a seek on
            // stops short when the cells are spent.
            if (reached - wanted).abs() <= SAME_S
                || (wanted >= self.total_s() && self.is_finished())
            {
                self.wanted_s = None;
            }
        } else if self.playing {
            let now_s = self.time_s();
            let mut target = now_s + dt_s * self.speed.factor();
            // Playing stops once at the glue-up and at each stop after
            // an operation, on its way past: the first it meets.
            let stop = self
                .stop_s
                .iter()
                .chain(&self.pauses_s)
                .copied()
                .filter(|&stop_s| now_s < stop_s - SAME_S && target >= stop_s)
                .min_by(f64::total_cmp);
            if let Some(stop_s) = stop {
                target = stop_s;
            }
            match self.turn_s() {
                // The top side plays up to the turn and stops there,
                // once, on the marker: Play goes on with the bottom.
                Some(turn_s) if !self.playback.is_finished() => {
                    self.playback.seek(target.min(turn_s), FRAME_CELLS);
                    if self.playback.is_finished() {
                        self.playing = false;
                    }
                }
                _ => {
                    self.seek(target, FRAME_CELLS);
                    if self.is_finished() {
                        self.playing = false;
                    }
                }
            }
            if let Some(stop_s) = stop
                && (self.time_s() - stop_s).abs() <= SAME_S
            {
                self.playing = false;
            }
        }
        self.playing || self.wanted_s.is_some()
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "test code reports failure by panicking"
    )]

    use std::sync::Arc;

    use super::*;
    use dc_geometry::{Point3, assert_approx_eq};
    use dc_job::sim::{
        CellSpec, Checkpoints, Cutter, CutterShape, Grid, Outcome, SimMove, SimRun, build,
    };

    /// Two runs of level passes on a board 60 × 40, 20 s and 10 s long.
    fn transport() -> (Transport, Arc<Heightfield>) {
        let pass = |y: f64, z: f64, seconds: f64| {
            SimMove::cut(Point3::new(5.0, y, z), Point3::new(55.0, y, z), seconds)
        };
        let shape = CutterShape {
            cutter: Cutter::Flat { radius_mm: 3.0 },
            plain: false,
        };
        let runs = vec![
            SimRun {
                cutter: shape,
                moves: vec![pass(8.0, 9.0, 10.0), pass(14.0, 9.0, 10.0)],
            },
            SimRun {
                cutter: shape,
                moves: vec![pass(30.0, 6.0, 10.0)],
            },
        ];
        let grid = Grid::of(60.0, 40.0, CellSpec::CellMm(0.5)).unwrap();
        let stock = Heightfield::uncut(grid, 12.0).unwrap();
        let mut kept = Checkpoints::default();
        let Outcome::Finished(finished) = build(
            stock,
            &runs,
            0,
            &mut |cut, f| kept.keep(cut, f),
            &mut |_| true,
        )
        .unwrap() else {
            panic!("not told to stop");
        };
        let finished = Arc::new(finished);
        let playback = Playback::at_end(runs.into(), kept, Arc::clone(&finished));
        (Transport::new(playback, Speed::X1), finished)
    }

    /// A job opens at the speed that plays it in nearest to half a
    /// minute; the speeds step up and down and stop at their ends.
    #[test]
    fn a_job_opens_at_the_speed_that_plays_it_in_half_a_minute() {
        assert_eq!(Speed::opening(20.0), Speed::X1);
        assert_eq!(Speed::opening(150.0), Speed::X5);
        assert_eq!(Speed::opening(14.0 * 60.0), Speed::X25);
        assert_eq!(Speed::opening(3600.0), Speed::X100);
        assert_eq!(Speed::opening(8.0 * 3600.0), Speed::X500);
        assert_eq!(Speed::opening(0.0), Speed::X1);
        assert_eq!(Speed::X25.faster(), Speed::X100);
        assert_eq!(Speed::X500.faster(), Speed::X500);
        assert_eq!(Speed::X25.slower(), Speed::X5);
        assert_eq!(Speed::X1.slower(), Speed::X1);
        assert_eq!(Speed::X500.label(), "500×");
    }

    /// Acceptance 139: a job opens at its end; Play starts it from the
    /// start, the time runs at the speed, the tool is drawn while it
    /// runs, and at the end it stops with the stock it opened with.
    #[test]
    fn play_runs_from_the_start_to_the_build() {
        let (mut transport, finished) = transport();
        assert!(!transport.playing());
        assert_approx_eq!(transport.time_s(), 30.0, 1e-12);
        assert!(transport.pose().is_none());
        assert!(!transport.frame(0.016), "paused and nowhere to go");

        transport.play();
        assert!(transport.frame(0.0), "back to the start, and playing");
        assert_approx_eq!(transport.time_s(), 0.0, 1e-12);
        transport.set_speed(Speed::X25);
        assert!(transport.frame(0.1));
        // A frame is held to a tenth of a second: 2.5 s at 25×.
        assert_approx_eq!(transport.time_s(), 2.5, 1e-9);
        assert!(transport.frame(5.0));
        assert_approx_eq!(transport.time_s(), 5.0, 1e-9);
        assert!(transport.pose().is_some());
        transport.pause();
        assert!(!transport.frame(0.1));
        assert_approx_eq!(transport.time_s(), 5.0, 1e-9);
        transport.toggle();
        let mut frames = 0;
        while transport.frame(0.1) {
            frames += 1;
            assert!(frames < 100);
        }
        assert!(!transport.playing());
        assert_eq!(transport.field(), &*finished);
        assert!(transport.pose().is_none());

        // A step back and on again leaves the job at its last moment
        // with only rapids that take no time still to pass: Play starts
        // again from there too, and does not end at once.
        transport.step_moves(-1);
        transport.step_moves(1);
        assert_approx_eq!(transport.time_s(), transport.total_s(), 1e-12);
        transport.play();
        assert!(transport.frame(0.0));
        assert_approx_eq!(transport.time_s(), 0.0, 1e-12);
        assert!(transport.playing());
    }

    /// Stop-after spec, capability 243 (acceptance 269): playing stops
    /// once at each stop after an operation, in order, and at the
    /// glue-up between them, the clock on each and which one said; Play
    /// goes on to the end.
    #[test]
    fn play_stops_once_at_each_stop_after_an_operation() {
        let (transport, finished) = transport();
        let mut transport = transport
            .with_stop(Some(15.0))
            .with_pauses(vec![10.0, 22.0]);
        assert_eq!(transport.pauses_s(), [10.0, 22.0]);
        transport.play();
        transport.set_speed(Speed::X100);
        let mut stops = Vec::new();
        for k in 0..4 {
            if k > 0 {
                transport.play();
            }
            let mut frames = 0;
            while transport.frame(0.1) {
                frames += 1;
                assert!(frames < 100);
            }
            stops.push((
                transport.time_s(),
                transport.at_pause(),
                transport.at_stop(),
            ));
        }
        let times: Vec<f64> = stops.iter().map(|s| s.0).collect();
        assert_eq!(times.len(), 4);
        assert_approx_eq!(times[0], 10.0, 1e-9);
        assert_approx_eq!(times[1], 15.0, 1e-9);
        assert_approx_eq!(times[2], 22.0, 1e-9);
        assert_eq!(
            stops.iter().map(|s| (s.1, s.2)).collect::<Vec<_>>(),
            [
                (Some(0), false),
                (None, true),
                (Some(1), false),
                (None, false)
            ]
        );
        assert!(transport.is_finished());
        assert_eq!(transport.field(), &*finished);
    }

    /// Carved-inlay addendum, capability 212: playing stops once at the
    /// glue-up, the clock on it and the stop said; Play goes on from
    /// there to the end, and a seek past it does not stop.
    #[test]
    fn play_stops_once_at_the_glue_up() {
        let (transport, finished) = transport();
        let mut transport = transport.with_stop(Some(20.0));
        assert_eq!(transport.stop_s(), Some(20.0));
        transport.play();
        transport.set_speed(Speed::X100);
        let mut frames = 0;
        while transport.frame(0.1) {
            frames += 1;
            assert!(frames < 100);
        }
        assert!(!transport.playing(), "stopped at the glue-up");
        assert_approx_eq!(transport.time_s(), 20.0, 1e-9);
        assert!(transport.at_stop());
        transport.play();
        while transport.frame(0.1) {
            frames += 1;
            assert!(frames < 200);
        }
        assert!(transport.is_finished());
        assert!(!transport.at_stop());
        assert_eq!(transport.field(), &*finished);
        // A seek across it goes straight there.
        transport.scrub(5.0);
        while transport.frame(0.1) {}
        transport.scrub(25.0);
        while transport.frame(0.1) {}
        assert_approx_eq!(transport.time_s(), 25.0, 1e-9);
    }

    /// A drag of the scrubber shows the stock at that moment, backwards
    /// as well as forwards, and stops the playing; a click on a run shows
    /// the stock as it leaves it.
    #[test]
    fn the_scrubber_and_the_rows_place_the_job() {
        let (mut transport, _) = transport();
        transport.play();
        transport.scrub(12.0);
        assert!(!transport.playing());
        assert_approx_eq!(transport.shown_s(), 12.0, 0.0);
        let mut frames = 0;
        while transport.frame(0.016) {
            frames += 1;
            assert!(frames < 100);
        }
        assert_approx_eq!(transport.time_s(), 12.0, 1e-9);
        assert_approx_eq!(transport.pose().unwrap().tip.x, 15.0, 1e-9);
        transport.scrub(999.0);
        assert_approx_eq!(transport.shown_s(), 30.0, 0.0);
        while transport.frame(0.016) {}
        assert!(transport.playback().is_finished());

        transport.to_run_end(0);
        assert_approx_eq!(transport.time_s(), 20.0, 1e-12);
        assert!(transport.take_dirty().is_some());
        transport.step_moves(-1);
        assert_approx_eq!(transport.time_s(), 10.0, 1e-12);
        transport.step_moves(2);
        assert_approx_eq!(transport.time_s(), 30.0, 1e-12);
    }
}
