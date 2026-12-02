// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Links in the window (`docs/specs/phase-7/design.md`, "Algorithms →
//! Links" and "Slices → 14"; functional spec, capabilities 136 to 139,
//! S27): the files the project's models were read from, looked at while
//! the project is open.
//!
//! [`Poller::tick`] runs once a frame. On a newly opened project, on the
//! window gaining the focus, and every [`PERIOD_S`] while the window has
//! it, each file `dc_app::links::Links::to_probe` names is asked for its
//! length and time ([`Sources::stat`]). What that means is the links':
//! a stat seen before costs nothing, a new one waits for a second poll
//! to agree, and then the file is read ([`Sources::read`]), hashed and
//! read as a model on a thread of its own, never on the window's. The
//! links are told what the read found when it lands.
//!
//! **A recorded path is never trusted.** Every look at one goes through
//! [`Sources`], whose two methods for a recorded path take the recorded
//! text and are `dreamcarve_shell::model_source::{stat_recorded,
//! read_recorded}`: a network path, a device path and a path that leaves
//! the project's folder are never handed over (`to_probe` leaves them
//! out) and would not be opened if they were. *Show in folder* and
//! *Open* hand the system only a path `dc_job::model::locate` made that
//! a stat has just found to be a regular file. A file the user names in
//! a dialog (*Relink…*, *Update from file…*) is read wherever it is.
//!
//! What a changed file does is the user's choice: the change line's
//! **Update** ([`Request::Update`]) makes one `Command::UpdateModels` of
//! the file as it was read, and **Ignore** hides the offer until the
//! file changes again. A model whose *Update automatically* switch is on
//! is updated without asking, announced in the status bar, and never
//! while the Export step is open: it is taken once the step is left.
//! After an update the line says what changed, with **Undo**, for
//! [`NOTICE_S`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use dc_app::links::{Applied, FileStat, applied, file_name};
use dc_app::{App, Command, CommandError, SnapshotId, StrKey};
use dc_job::model::{
    Located, Reread as Model, SourceFile, SourceStamp, Update, locate, place_added, relinked,
    update,
};
use dc_project::{ModelId, ModelSource};
use dreamcarve_shell::model_source::{self, Reread};

use super::window::Dialogs;

/// How often the files are looked at while the window has the focus,
/// seconds.
pub(crate) const PERIOD_S: f64 = 2.0;
/// How long the line that says what an update changed stays, seconds.
pub(crate) const NOTICE_S: f64 = 8.0;
/// How soon the window looks again while a file is being read.
const READING: Duration = Duration::from_millis(50);

/// The file system as the links see it. The window's is [`NativeSources`];
/// a test's records what was asked of it.
pub trait Sources: Send + Sync {
    /// What the file system says of the file a project in `project_dir`
    /// records as `recorded`, without reading it
    /// (`dreamcarve_shell::model_source::stat_recorded`).
    fn stat(&self, project_dir: Option<&Path>, recorded: &str) -> Option<FileStat>;

    /// The file a project in `project_dir` records as `recorded`, read
    /// (`dreamcarve_shell::model_source::read_recorded`).
    fn read(&self, project_dir: Option<&Path>, recorded: &str) -> Reread;

    /// The file the user named, read for the project at `project_file`
    /// (`dreamcarve_shell::model_source::read`): it may be anywhere.
    ///
    /// # Errors
    ///
    /// Why the file could not be read.
    fn read_named(&self, project_file: &Path, file: &Path)
    -> Result<(Vec<u8>, SourceFile), String>;

    /// Opens `file` in the program the system opens it with.
    fn open(&self, file: &Path);

    /// Shows `file` in the system's file manager.
    fn show(&self, file: &Path);
}

/// The computer's own file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeSources;

impl Sources for NativeSources {
    fn stat(&self, project_dir: Option<&Path>, recorded: &str) -> Option<FileStat> {
        model_source::stat_recorded(project_dir, recorded)
    }

    fn read(&self, project_dir: Option<&Path>, recorded: &str) -> Reread {
        model_source::read_recorded(project_dir, recorded)
    }

    fn read_named(
        &self,
        project_file: &Path,
        file: &Path,
    ) -> Result<(Vec<u8>, SourceFile), String> {
        model_source::read(project_file, file).map_err(|e| e.to_string())
    }

    fn open(&self, file: &Path) {
        let mut command = if cfg!(target_os = "macos") {
            std::process::Command::new("open")
        } else if cfg!(target_os = "windows") {
            std::process::Command::new("explorer")
        } else {
            std::process::Command::new("xdg-open")
        };
        let _ = command.arg(file).spawn();
    }

    fn show(&self, file: &Path) {
        let mut command = if cfg!(target_os = "macos") {
            let mut command = std::process::Command::new("open");
            command.arg("-R").arg(file);
            command
        } else if cfg!(target_os = "windows") {
            let mut select = std::ffi::OsString::from("/select,");
            select.push(file);
            let mut command = std::process::Command::new("explorer");
            command.arg(select);
            command
        } else {
            // No one way to select a file there: its folder.
            let mut command = std::process::Command::new("xdg-open");
            command.arg(file.parent().unwrap_or(file));
            command
        };
        let _ = command.spawn();
    }
}

/// What the change line or a model's Source asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Request {
    /// **Update**: take the file recorded at this path.
    Update(String),
    /// **Ignore**: hide the offer of the file recorded at this path.
    Ignore(String),
    /// **Undo** of the update the line reports.
    Undo,
    /// **Add** the bodies the file has gained.
    Add,
    /// Close the line that offers them.
    Dismiss,
    /// *Show in folder*, for this model's file.
    Show(ModelId),
    /// *Open*, for this model's file.
    Open(ModelId),
    /// *Relink…*: choose the file this model records.
    Relink(ModelId),
    /// *Update from file…*: update this model from a file chosen once.
    UpdateFrom(ModelId),
}

/// The line that says what an update did, where the offer was.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Notice {
    /// What it says.
    pub said: Applied,
    /// The snapshot the update left: **Undo** shows while the project is
    /// still that one.
    snapshot: Option<SnapshotId>,
    /// When the line goes, on the window's clock.
    until_s: f64,
    /// The update whose new bodies **Add** places.
    added: Option<Update>,
}

impl Notice {
    /// Whether **Undo** is offered: the update changed something, the
    /// project is as the update left it, and the line is still young.
    pub(crate) fn undoable(&self, app: &App, now_s: f64) -> bool {
        self.snapshot == Some(app.snapshot()) && now_s < self.until_s
    }

    /// Whether the file's new bodies are offered.
    pub(crate) const fn adds(&self) -> bool {
        self.added.is_some()
    }
}

/// A model file as it was read: what **Update** applies.
struct Held {
    stamp: SourceStamp,
    file: Arc<Model>,
}

/// Why a file is being read.
#[derive(Debug, Clone, PartialEq)]
enum Purpose {
    /// A poll found two stats that agree: tell the links.
    Probe(FileStat),
    /// **Update** or *Update automatically*, with the file not held.
    Update,
    /// *Update from file…* for this model.
    UpdateFrom(ModelId),
    /// *Relink…* of this model.
    Relink(ModelId),
}

/// Where the bytes come from.
enum From {
    /// The recorded path, in this folder.
    Recorded(Option<PathBuf>),
    /// A file the user named, for the project at this path.
    Named {
        project_file: PathBuf,
        file: PathBuf,
    },
}

/// What a read found.
enum Landed {
    /// The file's fingerprint; what it holds as a model, unless it holds
    /// what every model of it records; the path a named file is recorded
    /// as.
    Read {
        stamp: SourceStamp,
        file: Option<Arc<Model>>,
        recorded: Option<String>,
    },
    /// Nothing is there.
    Missing,
    /// It is there and does not read: why.
    Unreadable(String),
}

/// A file being read on its own thread.
struct Job {
    /// The path the project records it at; for a named file, its name.
    path: String,
    purpose: Purpose,
    /// [`App::replaced`] when it started: a read for a project that has
    /// since been closed is dropped.
    project: u64,
    landing: Receiver<Landed>,
}

/// What a frame's turn asks of the window.
#[derive(Debug, Default)]
pub(crate) struct Tick {
    /// Something for the status bar.
    pub message: Option<String>,
    /// When to draw again, if nothing else asks sooner.
    pub repaint: Option<Duration>,
}

/// The window's watch on the models' files.
pub(crate) struct Poller {
    sources: Arc<dyn Sources>,
    /// [`App::replaced`] of the project being watched.
    project: Option<u64>,
    /// Whether the window had the focus last frame.
    focused: bool,
    /// When the files are next looked at, on the window's clock.
    next_s: f64,
    /// Whether the last poll found a file to look at.
    probed: bool,
    jobs: Vec<Job>,
    /// The files that hold something other than their models record, as
    /// read, by recorded path.
    held: BTreeMap<String, Held>,
    /// What *Update automatically* last took, or failed to take, of each
    /// file: one fingerprint is tried once.
    followed: BTreeMap<String, SourceStamp>,
    /// Whether an automatic update is waiting for the Export step.
    waiting: bool,
    notice: Option<Notice>,
}

impl std::fmt::Debug for Poller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Poller")
            .field("jobs", &self.jobs.len())
            .field("waiting", &self.waiting)
            .finish_non_exhaustive()
    }
}

impl Poller {
    pub(crate) fn new(sources: Arc<dyn Sources>) -> Self {
        Self {
            sources,
            project: None,
            focused: false,
            next_s: 0.0,
            probed: false,
            jobs: Vec::new(),
            held: BTreeMap::new(),
            followed: BTreeMap::new(),
            waiting: false,
            notice: None,
        }
    }

    /// Whether a file is being read.
    pub(crate) fn busy(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// Whether an automatic update is waiting for the Export step to be
    /// left.
    pub(crate) const fn waiting(&self) -> bool {
        self.waiting
    }

    /// The line that says what the last update did, while it shows.
    pub(crate) const fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// The folder the project's relative sources are in.
    fn dir(app: &App) -> Option<PathBuf> {
        app.source().map(model_source::project_dir)
    }

    /// One frame's turn at `now_s` on the window's clock: what has been
    /// read is taken in, the files are looked at when it is time, and a
    /// file that is followed is taken, unless `exporting`.
    pub(crate) fn tick(
        &mut self,
        app: &mut App,
        now_s: f64,
        focused: bool,
        exporting: bool,
    ) -> Tick {
        let mut tick = Tick::default();
        let project = app.replaced();
        let mut due = false;
        if self.project != Some(project) {
            // Another project: nothing read for the last one is its.
            *self = Self::new(Arc::clone(&self.sources));
            self.project = Some(project);
            due = true;
        }
        // The window gained the focus: the user is back from the modeller.
        due |= focused && !self.focused;
        self.focused = focused;

        for job in std::mem::take(&mut self.jobs) {
            match job.landing.try_recv() {
                Ok(landed) if job.project == project => {
                    self.landed(app, job.path, job.purpose, landed, now_s, &mut tick);
                }
                Ok(_) | Err(TryRecvError::Disconnected) => {}
                Err(TryRecvError::Empty) => self.jobs.push(job),
            }
        }
        if due || (focused && now_s >= self.next_s) {
            self.poll(app);
            self.next_s = now_s + PERIOD_S;
        }
        // A file the project no longer records is no longer held.
        let models = &app.project().models;
        let recorded = |path: &String| {
            models
                .iter()
                .filter_map(|model| model.source.as_ref())
                .any(|source| source.path == *path)
        };
        self.held.retain(|path, _| recorded(path));
        self.followed.retain(|path, _| recorded(path));
        self.follow(app, exporting, now_s, &mut tick);

        if let Some(notice) = &self.notice {
            // The line goes when its time is up, unless it still offers
            // the file's new bodies.
            if now_s >= notice.until_s && notice.added.is_none() {
                self.notice = None;
            }
        }
        tick.repaint = if self.busy() {
            Some(READING)
        } else {
            let left = |until_s: f64| Duration::from_secs_f64((until_s - now_s).max(0.0));
            let poll = (focused && self.probed).then(|| left(self.next_s));
            let notice = self
                .notice
                .as_ref()
                .filter(|notice| now_s < notice.until_s)
                .map(|notice| left(notice.until_s));
            match (poll, notice) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        };
        tick
    }

    /// Looks at each file the links name: a stat each, and a read where
    /// two polls agree on something new.
    fn poll(&mut self, app: &mut App) {
        let dir = Self::dir(app);
        let files = app.links().to_probe(app.project(), dir.as_deref());
        self.probed = !files.is_empty();
        for (path, _) in files {
            if self.jobs.iter().any(|job| job.path == path) {
                continue;
            }
            match self.sources.stat(dir.as_deref(), &path) {
                Some(stat) if app.links().wants_read(&path, stat) => {
                    self.read(app, path, Purpose::Probe(stat), From::Recorded(dir.clone()));
                }
                // Seen before, seen for the first time, or gone: the
                // links read nothing for any of them.
                stat => app.links_mut().seen(&path, stat, || Err(String::new())),
            }
        }
    }

    /// Starts reading the file recorded as `path`, or the one `from`
    /// names, on a thread of its own.
    fn read(&mut self, app: &App, path: String, purpose: Purpose, from: From) {
        let sources = Arc::clone(&self.sources);
        // What the file's models record: a file that holds just that is
        // not read as a model again, unless it was asked for.
        let records: Vec<ModelSource> = app
            .project()
            .models
            .iter()
            .filter_map(|model| model.source.clone())
            .filter(|source| source.path == path)
            .collect();
        let asked = !matches!(purpose, Purpose::Probe(_));
        let parse = !matches!(purpose, Purpose::Relink(_));
        let name = path.clone();
        let (send, landing) = mpsc::channel();
        let failed = send.clone();
        let spawned = std::thread::Builder::new()
            .name("dreamcarve-links".to_owned())
            .spawn(move || {
                let read = |name: &str, bytes: &[u8], stamp: SourceStamp, recorded| {
                    let same = records.iter().all(|source| stamp.is_of(source));
                    if !parse || (same && !asked) {
                        return Landed::Read {
                            stamp,
                            file: None,
                            recorded,
                        };
                    }
                    match dc_app::links::reread(name, bytes) {
                        Ok(file) => Landed::Read {
                            stamp,
                            file: Some(Arc::new(file)),
                            recorded,
                        },
                        Err(reason) => Landed::Unreadable(reason),
                    }
                };
                let landed = match from {
                    From::Recorded(dir) => match sources.read(dir.as_deref(), &name) {
                        Reread::Read { bytes, stamp, .. } => {
                            read(file_name(&name), &bytes, stamp, None)
                        }
                        // A path that is not followed is never asked
                        // for; were it, nothing was opened.
                        Reread::Missing | Reread::NotFollowed(_) => Landed::Missing,
                        Reread::Unreadable(error) => Landed::Unreadable(error.to_string()),
                    },
                    From::Named { project_file, file } => {
                        match sources.read_named(&project_file, &file) {
                            Ok((bytes, source)) => read(
                                &super::files::file_name(&file),
                                &bytes,
                                source.stamp,
                                Some(source.path),
                            ),
                            Err(reason) => Landed::Unreadable(reason),
                        }
                    }
                };
                // Nobody listens once another project is open: fine.
                let _ = send.send(landed);
            });
        if let Err(e) = spawned {
            let _ = failed.send(Landed::Unreadable(e.to_string()));
        }
        self.jobs.push(Job {
            path,
            purpose,
            project: app.replaced(),
            landing,
        });
    }

    /// Takes in what a read found.
    fn landed(
        &mut self,
        app: &mut App,
        path: String,
        purpose: Purpose,
        landed: Landed,
        now_s: f64,
        tick: &mut Tick,
    ) {
        let strings = app.strings().clone();
        let not_read = |reason: &str| {
            strings.fmt(
                StrKey::LinksNotRead,
                &[("file", file_name(&path)), ("reason", reason)],
            )
        };
        let missing = || not_read(strings.get(StrKey::ModelStateMissing));
        match (purpose, landed) {
            (Purpose::Probe(stat), Landed::Read { stamp, file, .. }) => {
                match file {
                    Some(file) => {
                        self.held.insert(path.clone(), Held { stamp, file });
                    }
                    // The models' own bytes: what was held is the file's
                    // no longer.
                    None => {
                        if self.held.get(&path).is_some_and(|held| held.stamp != stamp) {
                            self.held.remove(&path);
                        }
                    }
                }
                app.links_mut().seen(&path, Some(stat), || Ok(stamp));
            }
            (Purpose::Probe(_), Landed::Missing) => {
                app.links_mut().seen(&path, None, || Err(String::new()));
            }
            (Purpose::Probe(stat), Landed::Unreadable(reason)) => {
                app.links_mut().seen(&path, Some(stat), || Err(reason));
            }
            (
                Purpose::Update,
                Landed::Read {
                    stamp,
                    file: Some(file),
                    ..
                },
            ) => {
                self.held.insert(path.clone(), Held { stamp, file });
                tick.message = self.update(app, &path, now_s);
            }
            (
                Purpose::UpdateFrom(model),
                Landed::Read {
                    stamp,
                    file: Some(file),
                    ..
                },
            ) => {
                // The model's own path names what is updated; the file
                // chosen is where it is read from, this once.
                let recorded = app
                    .project()
                    .models
                    .iter()
                    .find(|m| m.id == model)
                    .and_then(|m| m.source.as_ref())
                    .map(|source| source.path.clone());
                if let Some(recorded) = recorded {
                    tick.message = match update(app.project(), &recorded, &file, stamp) {
                        Ok(found) => self.apply(app, &found, now_s),
                        Err(e) => Some(strings.fmt(
                            StrKey::LinksFailed,
                            &[("file", &path), ("reason", &e.to_string())],
                        )),
                    };
                }
            }
            (
                Purpose::Relink(id),
                Landed::Read {
                    stamp,
                    recorded: Some(recorded),
                    ..
                },
            ) => {
                let Some(model) = app.project().models.iter().find(|m| m.id == id) else {
                    return;
                };
                let name = strings.fmt(StrKey::CommandSubjectOne, &[("name", &model.name)]);
                let source = relinked(model, recorded, stamp);
                let key = if stamp.is_of(&source) {
                    StrKey::LinksRelinked
                } else {
                    StrKey::LinksRelinkedChanged
                };
                let said = strings.fmt(key, &[("name", &name), ("file", &path)]);
                tick.message = Some(
                    match app.run(Command::RelinkModel {
                        id,
                        source: Some(source),
                    }) {
                        Ok(_) | Err(CommandError::NothingToDo) => said,
                        Err(e) => e.to_string(),
                    },
                );
                // The new path is looked at in this frame's poll.
                self.next_s = now_s;
            }
            (_, Landed::Unreadable(reason)) => tick.message = Some(not_read(&reason)),
            (_, Landed::Missing | Landed::Read { .. }) => tick.message = Some(missing()),
        }
    }

    /// **Update**: the file recorded as `path`, as it was read, replaces
    /// its models' geometry in one undo step. What the status bar says
    /// when it could not be.
    fn update(&mut self, app: &mut App, path: &str, now_s: f64) -> Option<String> {
        let Some(held) = self.held.get(path) else {
            // Not held (the offer was of a file read before the model
            // recorded something else): read it now, then update.
            if !self.jobs.iter().any(|job| job.path == path) {
                let dir = Self::dir(app);
                self.read(app, path.to_owned(), Purpose::Update, From::Recorded(dir));
            }
            return None;
        };
        match update(app.project(), path, &held.file, held.stamp) {
            Ok(found) => self.apply(app, &found, now_s),
            Err(e) => Some(app.strings().fmt(
                StrKey::LinksFailed,
                &[("file", file_name(path)), ("reason", &e.to_string())],
            )),
        }
    }

    /// Applies `found` as one undo step and puts up the line that says
    /// what it did. What the status bar says when it did nothing.
    fn apply(&mut self, app: &mut App, found: &Update, now_s: f64) -> Option<String> {
        let strings = app.strings().clone();
        let said = applied(&strings, app.project(), found);
        let ran = app.run(Command::UpdateModels(found.clone()));
        // A body that has gone leaves its model as it is, and so changed
        // for good: that is said once, here, and not offered again until
        // the file next changes.
        let project = app.project().clone();
        for id in &found.gone {
            app.links_mut().ignore(&project, id);
        }
        let snapshot = match ran {
            Ok(_) => Some(app.snapshot()),
            Err(CommandError::NothingToDo) => None,
            Err(e) => {
                return Some(strings.fmt(
                    StrKey::LinksFailed,
                    &[("file", file_name(&found.path)), ("reason", &e.to_string())],
                ));
            }
        };
        let added = (!found.added.is_empty()).then(|| found.clone());
        if snapshot.is_none() && added.is_none() && said.lines.is_empty() {
            return Some(said.title);
        }
        self.notice = Some(Notice {
            said,
            snapshot,
            until_s: now_s + NOTICE_S,
            added,
        });
        None
    }

    /// *Update automatically* (capability 139): each file whose model
    /// follows it and that has changed is taken, once, unless
    /// `exporting`; then it waits.
    fn follow(&mut self, app: &mut App, exporting: bool, now_s: f64, tick: &mut Tick) {
        let project = app.project();
        if !project
            .models
            .iter()
            .any(|model| model.source.as_ref().is_some_and(|source| source.follow))
        {
            self.waiting = false;
            return;
        }
        // Each file once, with what it was last read as, unless that
        // very fingerprint was taken or refused before.
        let due = |ids: Vec<ModelId>, followed: &BTreeMap<String, SourceStamp>| {
            let mut files: Vec<(String, SourceStamp)> = Vec::new();
            for model in project.models.iter().filter(|m| ids.contains(&m.id)) {
                let Some(source) = &model.source else {
                    continue;
                };
                let Some(stamp) = app.links().read_as(&source.path) else {
                    continue;
                };
                if followed.get(&source.path) != Some(&stamp)
                    && !files.iter().any(|(path, _)| *path == source.path)
                {
                    files.push((source.path.clone(), stamp));
                }
            }
            files
        };
        let files = due(app.links().to_follow(project, exporting), &self.followed);
        self.waiting =
            exporting && !due(app.links().to_follow(project, false), &self.followed).is_empty();
        for (path, stamp) in files {
            if !self.held.get(&path).is_some_and(|held| held.stamp == stamp) {
                // Read before this model followed it: read it again.
                if !self.jobs.iter().any(|job| job.path == path) {
                    self.followed.insert(path.clone(), stamp);
                    let dir = Self::dir(app);
                    self.read(app, path, Purpose::Update, From::Recorded(dir));
                }
                continue;
            }
            self.followed.insert(path.clone(), stamp);
            let said = self.update(app, &path, now_s);
            // Not asked for, so it is said where it is seen (capability
            // 139): the status bar, as well as the line.
            tick.message = said.or_else(|| {
                let notice = self.notice.as_ref()?;
                Some(
                    app.strings()
                        .fmt(StrKey::LinksFollowed, &[("change", &notice.said.title)]),
                )
            });
        }
    }

    /// What the change line or a model's Source asked for; what the
    /// status bar says of it.
    pub(crate) fn request(
        &mut self,
        app: &mut App,
        dialogs: &mut dyn Dialogs,
        request: Request,
        now_s: f64,
    ) -> Option<String> {
        match request {
            Request::Update(path) => self.update(app, &path, now_s),
            Request::Ignore(path) => {
                let project = app.project().clone();
                for model in &project.models {
                    if model.source.as_ref().is_some_and(|s| s.path == path) {
                        app.links_mut().ignore(&project, &model.id);
                    }
                }
                None
            }
            Request::Undo => {
                if self
                    .notice
                    .as_ref()
                    .is_some_and(|notice| notice.undoable(app, now_s))
                {
                    app.undo();
                    self.notice = None;
                }
                None
            }
            Request::Add => {
                let update = self.notice.take().and_then(|notice| notice.added)?;
                let count = update.added.len().to_string();
                let placed = place_added(app.project(), &update).map_err(CommandError::from);
                match placed.and_then(|placed| app.run(Command::AddModels(placed))) {
                    Ok(_) => Some(app.strings().fmt(
                        StrKey::AppMessageImportedModel,
                        &[("count", &count), ("name", file_name(&update.path))],
                    )),
                    Err(e) => Some(e.to_string()),
                }
            }
            Request::Dismiss => {
                self.notice = None;
                None
            }
            Request::Show(id) => match self.on_disk(app, &id) {
                Some(file) => {
                    self.sources.show(&file);
                    None
                }
                None => Some(app.strings().get(StrKey::ModelNoFileHelp).to_owned()),
            },
            Request::Open(id) => match self.on_disk(app, &id) {
                Some(file) => {
                    self.sources.open(&file);
                    None
                }
                None => Some(app.strings().get(StrKey::ModelNoFileHelp).to_owned()),
            },
            Request::Relink(id) => {
                let title = app.strings().get(StrKey::AppDialogRelinkTitle).to_owned();
                let file = dialogs.open_model(&title)?;
                self.named(app, &file, Purpose::Relink(id));
                None
            }
            Request::UpdateFrom(id) => {
                let title = app
                    .strings()
                    .get(StrKey::AppDialogUpdateFromTitle)
                    .to_owned();
                let file = dialogs.open_model(&title)?;
                self.named(app, &file, Purpose::UpdateFrom(id));
                None
            }
        }
    }

    /// Starts reading `file`, which the user named.
    fn named(&mut self, app: &App, file: &Path, purpose: Purpose) {
        // A project not saved yet has no folder: the file is recorded
        // where it is.
        let project_file = app.source().map(Path::to_path_buf).unwrap_or_default();
        self.read(
            app,
            super::files::file_name(file),
            purpose,
            From::Named {
                project_file,
                file: file.to_path_buf(),
            },
        );
    }

    /// The file of the model `id`, when its recorded path is one that is
    /// followed and a regular file is there now: the only path ever
    /// handed to the system.
    fn on_disk(&self, app: &App, id: &ModelId) -> Option<PathBuf> {
        let source = app
            .project()
            .models
            .iter()
            .find(|model| model.id == *id)?
            .source
            .as_ref()?;
        let dir = Self::dir(app);
        let Located::File(file) = locate(dir.as_deref(), &source.path) else {
            return None;
        };
        self.sources.stat(dir.as_deref(), &source.path)?;
        file.is_absolute().then_some(file)
    }
}
