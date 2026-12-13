// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The reach worker (`docs/specs/phase-7/rest-rough.md`, capability
//! 246): what a Surface Rough could not reach, and each smaller bit's
//! share of it, worked out off the window's thread, beside generation's
//! and the simulation's workers, at most
//! [`dc_app::reach::MOST_AT_ONCE`] at once, each on a thread of its own.
//!
//! The app says which jobs are due ([`App::reach_jobs`]) and whether one
//! out is still wanted ([`App::reach_wants`]); one that is not is told
//! to stop, and the engine asks between levels. A thread wakes the
//! window when its answer is in, so nothing polls while a job runs.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use dc_app::App;
use dc_app::reach::{Answer, Answered, MOST_AT_ONCE};
use eframe::egui;

/// The jobs out and the channel their answers come back on.
pub(crate) struct ReachWorker {
    ctx: egui::Context,
    send: Sender<Answered>,
    answers: Receiver<Answered>,
    /// Each job out, by key, with the flag that stops it.
    out: Vec<(u64, Arc<AtomicBool>)>,
}

impl std::fmt::Debug for ReachWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReachWorker")
            .field("out", &self.out.len())
            .finish_non_exhaustive()
    }
}

impl ReachWorker {
    /// A worker whose threads wake `ctx` when an answer is in.
    pub(crate) fn new(ctx: egui::Context) -> Self {
        let (send, answers) = mpsc::channel();
        Self {
            ctx,
            send,
            answers,
            out: Vec::new(),
        }
    }

    /// Whether a job is out.
    pub(crate) fn busy(&self) -> bool {
        !self.out.is_empty()
    }

    /// One frame's turn, once the panels have said what they show: the
    /// answers that came back handed to `app`, a job no longer wanted
    /// told to stop, and the jobs due started.
    pub(crate) fn tick(&mut self, app: &mut App) {
        while let Ok(answered) = self.answers.try_recv() {
            self.out.retain(|(key, _)| *key != answered.key);
            app.accept_reach(answered);
        }
        for (key, stop) in &self.out {
            if !app.reach_wants(*key) {
                stop.store(true, Ordering::Relaxed);
            }
        }
        let free = MOST_AT_ONCE.saturating_sub(self.out.len());
        if free == 0 {
            return;
        }
        let jobs = app.reach_jobs(free);
        if jobs.is_empty() {
            return;
        }
        let project = Arc::new(app.project().clone());
        for job in jobs {
            let key = job.key;
            let stop = Arc::new(AtomicBool::new(false));
            let (flag, send, ctx, project) = (
                Arc::clone(&stop),
                self.send.clone(),
                self.ctx.clone(),
                Arc::clone(&project),
            );
            let started = thread::Builder::new().name("reach".into()).spawn(move || {
                let answered =
                    dc_app::reach::execute(&project, &job, &mut || flag.load(Ordering::Relaxed));
                if send.send(answered).is_ok() {
                    ctx.request_repaint();
                }
            });
            if started.is_ok() {
                self.out.push((key, stop));
            } else {
                // No thread: nothing can be worked out, and it says so by
                // showing nothing.
                app.accept_reach(Answered {
                    key,
                    answer: Answer::Failed,
                });
            }
        }
    }
}
