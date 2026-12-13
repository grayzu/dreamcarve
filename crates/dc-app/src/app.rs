// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The application state (`docs/specs/phase-4/design.md`, "Data model →
//! dc-app"): one project history with its labels, the selection, the view,
//! the generation bookkeeping, the strings, the preferences, and the bytes
//! last saved, which decide whether the project is dirty (functional spec,
//! capability 51). Every mutation of the project is a [`Command`] through
//! [`App::run`]; the shell never edits model fields in place.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dc_geometry::FLATTEN_TOLERANCE_DEFAULT_MM;
use dc_job::{Check, EmitOp, Finding, Findings};
use dc_project::{
    BitmapId, CURRENT_VERSION, Heights, InstanceId, MachineOrigin, MigrationNote, Operation,
    OperationId, OriginXy, OriginZ, Problem, Project, SettingReset, SourceMap, Stock, TabId, Units,
};

use crate::command::Command;
use crate::editor::targets::Editing;
use crate::error::CommandError;
use crate::generation::{Fnv, Generation, Job, JobResult, SnapshotId, Work};
use crate::history::LabelledHistory;
use crate::import::{DrawingImport, Dropped, FileKind, ModelImport, PictureImport, Purpose};
use crate::prefs::Prefs;
use crate::scene::{Scene, TargetMarks};
use crate::selection::{ClickMode, Selection};
use crate::strings::{StrKey, Strings};
use crate::view::{ColourMode, View, Visibility};

/// A new project's stock, mm, square (capability 51).
const DEFAULT_STOCK_MM: f64 = 100.0;
/// A new project's name, before it is saved.
const UNTITLED: &str = "untitled";

/// The app's state: everything but the window.
#[derive(Debug, Clone, PartialEq)]
pub struct App {
    history: LabelledHistory,
    selection: Selection,
    /// The operation the editor shows: the Operations list's selection,
    /// independent of the shapes selected (`experience.md`, section 8,
    /// "Selection"), so *Add selection* can read the Viewport's.
    editing: Option<OperationId>,
    /// The operation whose row the pointer is over in the list: its
    /// targets are marked as a preview until the pointer leaves
    /// (capability 67).
    previewed: Option<OperationId>,
    /// Target editing, while it is on: the draft of one operation's
    /// targets (capability 67).
    target_edit: Option<Editing>,
    /// The Viewport's tool in use and what it has begun (phase 5,
    /// capability 81; `crate::tool`).
    pub(crate) tool: crate::tool::Session,
    /// What was last cut or copied (phase 5, capability 98): kept when
    /// another project is opened.
    pub(crate) clipboard: crate::clipboard::Clipboard,
    /// The fonts on hand (capability 91): the bundled ones, and those
    /// the shell read from the user's fonts folder.
    fonts: crate::fonts::Fonts,
    /// The simulations made of the project and what is under way (phase
    /// 6, capability 108; `crate::sim`). Nothing of it is saved, and
    /// nothing reads it back (S22).
    pub(crate) sim: crate::sim::SimSession,
    view: View,
    generation: Generation,
    strings: Strings,
    prefs: Prefs,
    /// Where the project was opened from or last saved to.
    source: Option<PathBuf>,
    /// The clean state, when there is one: the project as opened,
    /// serialized, or the bytes the shell last wrote. What
    /// [`App::is_dirty`] compares the current snapshot against.
    saved: Option<Vec<u8>>,
    dirty: bool,
    /// Validation of the current snapshot, run on every change.
    validation: Findings,
    /// Validation's, generation's and `finish`'s findings, merged
    /// (`warnings::merge`).
    findings: Findings,
    /// `findings`, errors then warnings, in `check`'s order, each
    /// message as the app shows it (`warnings::present`).
    listed: Vec<Finding>,
    /// The artwork checks of the current snapshot's shapes
    /// ([`App::artwork_checks`]), and the digest of the shapes they were
    /// read from: they are read again only when a shape changed.
    artwork: Vec<Check>,
    artwork_digest: Option<u64>,
    /// What opening the file (its migration) or importing into it noted,
    /// for the Warnings panel; cleared when the file is saved.
    notes: Vec<String>,
    /// The app's own hints ([`App::hints`]): the session's, kept whatever
    /// project is open.
    hints: Vec<String>,
    /// Where each value is in the file's text, as opened or last saved,
    /// so a finding's line names its position as `check`'s does.
    source_map: Option<SourceMap>,
    /// The settings the last command reset, when it switched the
    /// post-processor (functional spec, capability 62).
    last_resets: Vec<SettingReset>,
    /// The thickness before the last change of it in the window, while
    /// no command but a depth's has followed (twins-and-through
    /// capability 198): what the Stock step's list compares with.
    thickness_was_mm: Option<f64>,
    /// Whether the *Add twins* note was closed (twins-and-through
    /// capability 190): for the session, never saved.
    add_twins_dismissed: bool,
    /// What a Surface Rough could not reach, and what each smaller bit
    /// would reach of it (rest-rough addendum, capabilities 244 to 246;
    /// `crate::reach`): worked out when the window shows it, never
    /// while generating, and never saved.
    pub(crate) reach: crate::reach::Reach,
    /// What the Viewport draws, rebuilt with the snapshot and the results.
    /// What the session knows of the models' source files (phase 7,
    /// capability 137). Session state: never saved, and empty for a
    /// project just opened.
    links: crate::links::Links,
    scene: Scene,
    /// The side of a two-sided project being looked at
    /// ([`App::face`], `crate::sides`). Session state, never saved; the
    /// top whenever the project has one side.
    pub(crate) face: dc_project::Face,
    /// How many times the project has been replaced (New, Open, New from
    /// drawing), so the shell can tell a new project from an edit.
    replaced: u64,
}

/// What opening a file reported (capability 51): the migration notes and
/// the loader's validation problems, for the Warnings panel.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    /// What the migration to the current version changed.
    pub notes: Vec<MigrationNote>,
    /// What validation found in the opened project.
    pub problems: Vec<Problem>,
}

impl App {
    /// An app on `project` with nothing to undo and no file behind it.
    #[must_use]
    pub fn new(project: Project, strings: Strings, prefs: Prefs) -> Self {
        let validation = dc_job::validation(&project);
        let generation = Generation::new(&project, !validation.has_errors());
        // The toolpath display is remembered between sessions (capability
        // 73); the camera and the hidden operations are this session's.
        let view = View {
            visibility: prefs.visibility,
            colour: prefs.colour,
            ..View::default()
        };
        let mut app = Self {
            history: LabelledHistory::new(project),
            selection: Selection::Nothing,
            editing: None,
            previewed: None,
            target_edit: None,
            tool: crate::tool::Session::default(),
            clipboard: crate::clipboard::Clipboard::default(),
            fonts: crate::fonts::Fonts::bundled(),
            sim: crate::sim::SimSession::default(),
            view,
            generation,
            strings,
            prefs,
            source: None,
            saved: None,
            dirty: false,
            validation,
            findings: Findings::default(),
            listed: Vec::new(),
            artwork: Vec::new(),
            artwork_digest: None,
            notes: Vec::new(),
            hints: Vec::new(),
            source_map: None,
            last_resets: Vec::new(),
            thickness_was_mm: None,
            add_twins_dismissed: false,
            reach: crate::reach::Reach::default(),
            links: crate::links::Links::default(),
            scene: Scene::default(),
            face: dc_project::Face::Top,
            replaced: 0,
        };
        app.refresh_artwork();
        app.refresh_findings();
        app.rebuild_scene();
        app
    }

    /// The project *New* makes (capability 51): a 100 × 100 mm stock,
    /// thickness unset, origin bottom-left at the stock top, no heights,
    /// grblHAL at its latest version, no tools, operations or shapes.
    ///
    /// # Errors
    ///
    /// [`CommandError::PostProcessor`] if the bundled grblHAL definition
    /// cannot be read, which no release ships.
    pub fn new_project() -> Result<Project, CommandError> {
        Ok(Self::new_project_on(Prefs::default().new_project_post()?))
    }

    /// The project *New* makes on `post_processor`, the machine the user
    /// chose for new projects ([`Prefs::new_project_post`], capability
    /// 51a); otherwise as [`App::new_project`].
    #[must_use]
    pub fn new_project_on(post_processor: dc_project::PostProcessorRef) -> Project {
        Project {
            version: CURRENT_VERSION,
            name: UNTITLED.to_owned(),
            display_units: Units::Mm,
            flatten_tolerance_mm: FLATTEN_TOLERANCE_DEFAULT_MM,
            arc_fit_tolerance_mm: Some(dc_job::project_from::ARC_FIT_TOLERANCE_MM),
            stock: Stock {
                width_mm: DEFAULT_STOCK_MM,
                height_mm: DEFAULT_STOCK_MM,
                thickness_mm: None,
                sides: dc_project::Sides::One,
            },
            origin: MachineOrigin {
                xy: OriginXy::BottomLeft,
                z: OriginZ::StockTop,
            },
            heights: Heights::unset(),
            tools: Vec::new(),
            operations: Vec::new(),
            tabs: Vec::new(),
            groups: Vec::new(),
            instances: Vec::new(),
            bitmaps: Vec::new(),
            post_processor,
            definitions: BTreeMap::new(),
            models: Vec::new(),
            model_tabs: Vec::new(),
        }
    }

    /// Opens the project in `bytes`, read from `path` when there is one:
    /// the history is cleared, the selection dropped, and the project as
    /// loaded becomes the clean state (acceptance 62). The clean state is
    /// the loaded project serialized, not the bytes read: a hand-formatted
    /// or older-version file opens clean, since nothing of the user's has
    /// changed, and saving it writes the current layout.
    ///
    /// # Errors
    ///
    /// [`CommandError::Load`] when the bytes are not a project; the app
    /// keeps the project it had.
    pub fn open(&mut self, bytes: &[u8], path: Option<PathBuf>) -> Result<Opened, CommandError> {
        let loaded = dc_project::load(bytes)?;
        let clean = dc_project::save(&loaded.project)
            .ok()
            .map(String::into_bytes);
        self.replace_project(loaded.project, path, clean);
        // `check` locates findings in the file as read and prints what the
        // migration changed first (#498): so does the Warnings panel.
        self.source_map = source_map(bytes);
        self.notes = loaded.notes.iter().map(ToString::to_string).collect();
        Ok(Opened {
            notes: loaded.notes,
            problems: loaded.problems,
        })
    }

    /// Makes `project` the whole history, as *New* does.
    pub fn reset(&mut self, project: Project) {
        self.replace_project(project, None, None);
    }

    fn replace_project(&mut self, project: Project, path: Option<PathBuf>, saved: Option<Vec<u8>>) {
        self.validation = dc_job::validation(&project);
        self.generation = Generation::after(
            self.generation.snapshot(),
            &project,
            !self.validation.has_errors(),
        );
        self.history = LabelledHistory::new(project);
        self.selection = Selection::Nothing;
        self.editing = None;
        self.previewed = None;
        self.target_edit = None;
        // Another project: nothing simulated of the last one is its.
        self.sim = crate::sim::SimSession::default();
        // Nor is anything seen of the last one's files.
        self.links = crate::links::Links::default();
        self.source = path;
        self.saved = saved;
        self.notes.clear();
        self.source_map = None;
        self.last_resets.clear();
        self.thickness_was_mm = None;
        self.replaced += 1;
        // Another project is looked at from its top.
        self.face = dc_project::Face::Top;
        self.keep_to_side();
        self.refresh_dirty();
        self.refresh_artwork();
        self.refresh_findings();
        self.rebuild_scene();
    }

    /// How many times the project has been replaced since the app began:
    /// *New*, *Open*, *New from drawing* and an example each count one;
    /// an edit, undo or save does not. The shell compares it between
    /// frames to apply what a newly opened project starts with (the
    /// step it opens on, and no tool in the Inspector).
    #[must_use]
    pub const fn replaced(&self) -> u64 {
        self.replaced
    }

    /// Imports the drawing `sheet` shows into the project, placed as
    /// drawn, as one undo step (*Import plaque.dxf*), and selects the new
    /// shapes (functional spec, capability 55). Each of the importer's
    /// warnings becomes one note in the Warnings panel ([`App::notes`]),
    /// and so does each artwork check the sheet listed that only the
    /// drawing can be read for; the two the shapes can be read for are
    /// the panel's own from here on ([`App::artwork_checks`]).
    ///
    /// # Errors
    ///
    /// [`CommandError::NotImportable`] with the sheet's reason when its
    /// *Import* is disabled; nothing changes.
    pub fn import_drawing(&mut self, sheet: &DrawingImport) -> Result<String, CommandError> {
        let command = sheet.command().ok_or_else(|| CommandError::NotImportable {
            reason: sheet.blocked().unwrap_or_default(),
        })?;
        let label = self.run(command)?;
        self.note_import(sheet);
        Ok(label)
    }

    /// Replaces the project with a new one round the drawing `sheet`
    /// shows, as *New from drawing…* does (functional spec, capability 51
    /// and open question 1): what `dreamcarve init` builds, named by the
    /// file's stem, on the machine chosen for new projects
    /// ([`Prefs::new_project_post`]) in the drawing's units (a DXF made in
    /// inches is a project in inches), with the stock and the
    /// shapes only (no placeholder tool, no Profile).
    /// The history is cleared and the project has no file yet, as after
    /// *New*; the importer's warnings become its notes.
    ///
    /// # Errors
    ///
    /// [`CommandError::NotImportable`] when the sheet's *Import* is
    /// disabled, and [`CommandError::Job`] when `init` would refuse the
    /// drawing (a stock past the coordinate limit); nothing changes.
    pub fn new_from_drawing(&mut self, sheet: &DrawingImport) -> Result<(), CommandError> {
        let drawing = sheet.drawing().ok_or_else(|| CommandError::NotImportable {
            reason: sheet.blocked().unwrap_or_default(),
        })?;
        let post_processor = self.prefs.new_project_post()?;
        // The units the drawing is in, as `init` takes them: those chosen
        // in the sheet, else a DXF's own, so a drawing made in inches is a
        // project in inches; else millimetres.
        let units = sheet
            .units()
            .or_else(|| {
                sheet
                    .declared_units()
                    .map(dc_import::DxfUnits::display_units)
            })
            .unwrap_or(Units::Mm);
        let project = dc_job::project_from::drawing(
            sheet.stem(),
            drawing.clone(),
            post_processor,
            units,
            false,
        )?;
        self.reset(project);
        self.note_import(sheet);
        Ok(())
    }

    /// Adds the picture `sheet` shows to the project as its next bitmap,
    /// at the stock's bottom-left corner, as one undo step (*Import
    /// photo.png*): the bitmap `dreamcarve image add` adds (functional
    /// spec, capability 56, acceptance 65). What decoding converted (a
    /// colour picture's grayscale) becomes a note in the Warnings panel
    /// ([`App::notes`]). The new picture becomes the selection, alone, so
    /// it can be moved at once.
    ///
    /// # Errors
    ///
    /// [`CommandError::NotImportable`] with the sheet's reason when its
    /// *Import* is disabled, and [`CommandError::Job`] if the picture
    /// cannot be stored; nothing changes.
    pub fn import_picture(&mut self, sheet: &PictureImport) -> Result<String, CommandError> {
        let command = sheet.command().ok_or_else(|| CommandError::NotImportable {
            reason: sheet.blocked(&self.strings).unwrap_or_default(),
        })?;
        let label = self.run(command)?;
        self.note_picture(sheet);
        Ok(label)
    }

    /// Replaces the project with a new one round the picture `sheet`
    /// shows, as *New from picture…* does (functional spec, capability
    /// 51): what `dreamcarve init` builds for a picture, named by the
    /// file's stem, on the machine chosen for new projects in millimetres: the
    /// stock sized round the picture with `init`'s margin, the bitmap, the
    /// 60° V-bit and one Photo V-Carve with `init`'s defaults. The history
    /// is cleared and the project has no file yet, as after *New*; what
    /// decoding converted becomes its notes.
    ///
    /// # Errors
    ///
    /// [`CommandError::NotImportable`] when the sheet's *Import* is
    /// disabled, and [`CommandError::Job`] when `init` would refuse the
    /// picture; nothing changes.
    pub fn new_from_picture(&mut self, sheet: &PictureImport) -> Result<(), CommandError> {
        let not_importable = || CommandError::NotImportable {
            reason: sheet.blocked(&self.strings).unwrap_or_default(),
        };
        let pixels = sheet.pixels().ok_or_else(not_importable)?;
        let size = sheet.size().ok_or_else(not_importable)?;
        let post_processor = self.prefs.new_project_post()?;
        let project = dc_job::project_from::picture(
            sheet.stem(),
            pixels,
            size,
            post_processor,
            Units::Mm,
            false,
        )?;
        self.reset(project);
        self.note_picture(sheet);
        Ok(())
    }

    /// Adds the models `sheet` shows to the project, placed for it as it
    /// is now, as one undo step (*Add model “leaf”*, or *Add 3 models*
    /// for a file of several bodies): what `dreamcarve model add` adds
    /// (phase 7 functional spec, capabilities 128 to 132). The new
    /// instances become the selection. The reader's notes become notes
    /// in the Warnings panel.
    ///
    /// # Errors
    ///
    /// [`CommandError::NotImportable`] with the reason when the file was
    /// not read or the model cannot be placed (units not chosen, a stock
    /// with no thickness); nothing changes.
    pub fn import_model(&mut self, sheet: &ModelImport) -> Result<String, CommandError> {
        let command = sheet
            .command(self.project())
            .map_err(|reason| CommandError::NotImportable { reason })?;
        let label = self.run(command)?;
        self.note_model(sheet);
        Ok(label)
    }

    /// Replaces the project with a new one round the model `sheet`
    /// shows, as *New from model…* does (capability 128): what
    /// `dreamcarve init` builds for the file, on the machine chosen for
    /// new projects, the stock sized round the model and as thick as the
    /// model is high, with no tool and no operation. The history is
    /// cleared and the project has no file yet.
    ///
    /// # Errors
    ///
    /// [`CommandError::NotImportable`] with the reason when the sheet's
    /// button is disabled or `init` would refuse the model; nothing
    /// changes.
    pub fn new_from_model(&mut self, sheet: &ModelImport) -> Result<(), CommandError> {
        let post_processor = self.prefs.new_project_post()?;
        let project = sheet
            .project(post_processor)
            .map_err(|reason| CommandError::NotImportable { reason })?;
        self.reset(project);
        self.note_model(sheet);
        Ok(())
    }

    /// What reading the model's file left out, as the Warnings panel's
    /// notes.
    fn note_model(&mut self, sheet: &ModelImport) {
        for note in sheet.panel_notes(&self.strings) {
            self.add_note(note);
        }
    }

    /// What decoding the picture converted, as the Warnings panel's notes.
    fn note_picture(&mut self, sheet: &PictureImport) {
        for note in sheet.notes(&self.strings) {
            self.add_note(note);
        }
    }

    /// A file dropped on the window, `bytes` read from `path` by the shell
    /// (functional spec, capabilities 51, 55 and 56), by its kind
    /// ([`FileKind::of`]): a `.dcv` opens, as [`App::open`]; a drawing or
    /// a picture changes nothing yet and returns the model of the sheet
    /// the window shows, to add it to the open project. The shell asks
    /// about unsaved changes before it passes a project here.
    ///
    /// # Errors
    ///
    /// [`CommandError::NotImportable`] naming the file when it is none of
    /// those, and [`CommandError::Load`] when a `.dcv` is not a project;
    /// the app keeps the project it had.
    pub fn drop_file(&mut self, path: &Path, bytes: Vec<u8>) -> Result<Dropped, CommandError> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match FileKind::of(&name) {
            Some(FileKind::Project) => self
                .open(&bytes, Some(path.to_path_buf()))
                .map(Dropped::Project),
            Some(FileKind::Drawing(format)) => Ok(Dropped::Drawing(Box::new(DrawingImport::open(
                format,
                &name,
                bytes,
                Purpose::Import,
            )))),
            Some(FileKind::Picture(format)) => Ok(Dropped::Picture(Box::new(PictureImport::open(
                format,
                &name,
                &bytes,
                Purpose::Import,
            )))),
            // The shell reads a model with its source; dropped here it
            // has none.
            Some(FileKind::Model(format)) => Ok(Dropped::Model(Box::new(ModelImport::open(
                format,
                &name,
                &bytes,
                None,
                Purpose::Import,
            )))),
            None => Err(CommandError::NotImportable {
                reason: self
                    .strings
                    .fmt(StrKey::AppMessageDroppedUnknown, &[("name", &name)]),
            }),
        }
    }

    /// What the import leaves as the Warnings panel's notes
    /// ([`DrawingImport::notes`]): the importer's warnings and the artwork
    /// checks only the drawing could be read for, each under the file's
    /// name.
    fn note_import(&mut self, sheet: &DrawingImport) {
        for note in sheet.notes(&self.strings) {
            self.add_note(note);
        }
    }

    /// The current snapshot.
    #[must_use]
    pub fn project(&self) -> &Project {
        self.history.current()
    }

    /// The file the project came from or was last saved to.
    #[must_use]
    pub fn source(&self) -> Option<&Path> {
        self.source.as_deref()
    }

    /// The current snapshot as the file the CLI would write, for the shell
    /// to save. The app stays dirty until [`App::mark_saved`].
    ///
    /// # Errors
    ///
    /// [`CommandError::Save`] when the project cannot be serialized.
    pub fn serialize(&self) -> Result<String, CommandError> {
        Ok(dc_project::save(self.project())?)
    }

    /// Names the project `name`, the stem of the file it is about to be
    /// saved to, before [`App::serialize`]: a project's name follows its
    /// file, so the program headers and the setup sheet say what the file
    /// is called, as the window title does (the testers of 0.6.0-alpha.1
    /// found `Project: untitled` in programs saved as `millers-sign`).
    /// Every snapshot takes the name, so undo never brings the old one
    /// back, and it is no undo step. Nothing happens when the project
    /// already has that name.
    pub fn name_after_file(&mut self, name: &str) {
        if name.is_empty() || self.project().name == name {
            return;
        }
        self.history.rename(name);
        self.snapshot_changed();
    }

    /// Records that the shell wrote `bytes` to `path` (or to the source
    /// when `None`), so the project is clean until the next change.
    pub fn mark_saved(&mut self, bytes: &[u8], path: Option<PathBuf>) {
        if path.is_some() {
            self.source = path;
        }
        self.saved = Some(bytes.to_vec());
        // The file now holds the current version: nothing migrated.
        self.source_map = source_map(bytes);
        self.notes.clear();
        self.refresh_dirty();
    }

    /// The file name the Warnings panel's lines are prefixed with, as
    /// `check` prints them run in the file's folder: the source's name,
    /// or the project's with `.dcv` before it has a file.
    #[must_use]
    pub fn file_name(&self) -> String {
        self.source
            .as_deref()
            .and_then(Path::file_name)
            .map_or_else(
                || format!("{}.dcv", self.project().name),
                |n| n.to_string_lossy().into_owned(),
            )
    }

    /// Where each value of the file is, while the project is what the file
    /// holds; `None` once it is edited (the file's positions no longer
    /// name the values checked) or with no file.
    #[must_use]
    pub fn source_map(&self) -> Option<&SourceMap> {
        self.source_map.as_ref().filter(|_| !self.dirty)
    }

    /// What opening or importing noted, oldest first, for the Warnings
    /// panel.
    #[must_use]
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The app's own hints, for the Warnings drawer: what the session has
    /// to say that is not about the project and that `check` does not
    /// print (the preferences file could not be read and defaults are in
    /// use). Each is a row of the hint tier, first among the project's,
    /// and counted with the hints; *Copy*, which is `check`'s text,
    /// leaves them out ([`crate::warnings::copy_text`]). They are the
    /// shell's to set and to take away, and stay through *Open* and
    /// *New*.
    #[must_use]
    pub fn hints(&self) -> &[String] {
        &self.hints
    }

    /// Sets the app's own hints ([`App::hints`]); none takes them away.
    pub fn set_hints(&mut self, hints: Vec<String>) {
        self.hints = hints;
    }

    /// Adds a note to the Warnings panel: an importer's warning about what
    /// a drawing it read left out ([`App::import_drawing`]).
    pub fn add_note(&mut self, note: String) {
        self.notes.push(note);
    }

    /// Whether the project has unsaved changes (capability 51): the
    /// current snapshot serialized differs from the clean state (the
    /// project as opened, or the bytes last saved), or, with no file yet,
    /// the project has been edited. Undoing every change makes it clean
    /// again.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    fn refresh_dirty(&mut self) {
        self.dirty = match &self.saved {
            Some(bytes) => dc_project::save(self.project())
                .map_or(true, |text| text.as_bytes() != bytes.as_slice()),
            None => self.history.can_undo(),
        };
    }

    /// Applies `command` to the current snapshot, pushes the result under
    /// its label and returns the label. New shapes and a new operation
    /// become the selection.
    ///
    /// # Errors
    ///
    /// The command's [`CommandError`], or [`CommandError::EditingTargets`]
    /// while an operation's targets are being edited; nothing changes.
    pub fn run(&mut self, command: Command) -> Result<String, CommandError> {
        if self.target_edit.is_some() {
            return Err(CommandError::EditingTargets);
        }
        let after = command.apply(self.history.current())?;
        Ok(self.commit(&command, after))
    }

    /// *Place tabs* on Profile `op` (functional spec, capability 69): runs
    /// [`Command::PlaceTabs`], `tabs place <dcv> <op>`'s placing, as one
    /// step, and adds what placing found (an overlap, a layout covering
    /// more than half a path, `tab_on_hole`) to the Warnings panel's notes,
    /// as the CLI prints it, since generation does not warn about all of
    /// it again.
    ///
    /// # Errors
    ///
    /// The command's [`CommandError`] (the operation is not a Profile,
    /// holds no request, or cannot be placed); nothing changes.
    pub fn place_tabs(&mut self, op: &OperationId) -> Result<String, CommandError> {
        if self.target_edit.is_some() {
            return Err(CommandError::EditingTargets);
        }
        let (mut after, warnings) = dc_job::tabs::place_request(self.history.current(), op)?;
        crate::command::share_linked(self.history.current(), &mut after);
        let label = self.commit(&Command::PlaceTabs { op: op.clone() }, after);
        for w in &warnings {
            let message = match w.op() {
                Some(op) => format!("operation `{op}`: {w}"),
                None => w.to_string(),
            };
            self.notes.push(format!("{}: {message}", w.code().as_str()));
        }
        Ok(label)
    }

    /// Pushes `after`, what `command` made of the current snapshot, under
    /// its label and returns the label.
    fn commit(&mut self, command: &Command, after: Project) -> String {
        // A tab's size typed in the Properties panel is the size the Tab
        // tool adds next (capability 69).
        if let Command::UpdateTabs(tabs) = command
            && let Some(tab) = tabs.last()
        {
            self.prefs.tab = crate::prefs::TabSize {
                width_mm: tab.width_mm,
                height_mm: tab.height_mm,
                shape: tab.shape,
            };
        }
        let before = self.history.current();
        let label = command.label(&self.strings, before, &after);
        // `apply` keeps only the project; what the switch reset is asked
        // again, from the same pure function, for the panel to report.
        self.last_resets = match &command {
            Command::SwitchPost { id } => dc_project::switch_post(&before.post_processor, id)
                .map(|(_, resets)| resets)
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        // The thickness a change in the window started from, kept while
        // the Stock step's *Make it Through* buttons are pressed.
        self.thickness_was_mm = match &command {
            Command::SetStock(stock) if stock.thickness_mm != before.stock.thickness_mm => {
                self.thickness_was_mm.or(before.stock.thickness_mm)
            }
            Command::SetStock(_) | Command::SetDepths(_) => self.thickness_was_mm,
            _ => None,
        };
        let new_instances: Vec<InstanceId> = after
            .instances
            .iter()
            .filter(|i| !before.instances.iter().any(|b| b.id == i.id))
            .map(|i| i.id.clone())
            .collect();
        let new_operations: Vec<OperationId> = after
            .operations
            .iter()
            .filter(|o| !before.operations.iter().any(|b| b.id() == o.id()))
            .map(|o| o.id().clone())
            .collect();
        let new_tabs: Vec<TabId> = match command {
            Command::AddTab(tab) => vec![tab.id.clone()],
            Command::AddModelTab(tab) => vec![tab.id.clone()],
            _ => Vec::new(),
        };
        let new_bitmaps: Vec<BitmapId> = after
            .bitmaps
            .iter()
            .filter(|b| !before.bitmaps.iter().any(|was| was.id == b.id))
            .map(|b| b.id.clone())
            .collect();
        self.history.push(after, label.clone());
        // What a command made becomes the selection, alone.
        if !new_tabs.is_empty() {
            self.selection = Selection::Tabs(new_tabs);
        } else if !new_instances.is_empty() {
            self.selection = Selection::Instances(new_instances);
        } else if let [id] = new_operations.as_slice() {
            // A twin made on the other side (twins-and-through capability
            // 190) leaves the side switch, and the editor, where they
            // were: the editor shows the side shown.
            let shown = self.history.current().operations.iter().any(|o| {
                o.id() == id && (o.face() == self.face || !self.project().stock.sides.is_two())
            });
            if shown {
                self.selection = Selection::Operation(id.clone());
                self.editing = Some(id.clone());
            }
        } else if !new_bitmaps.is_empty() {
            self.selection = Selection::Bitmaps(new_bitmaps);
        }
        self.snapshot_changed();
        label
    }

    /// Steps back one snapshot; the label of the step undone. Nothing
    /// while an operation's targets are being edited.
    pub fn undo(&mut self) -> Option<String> {
        if self.target_edit.is_some() {
            return None;
        }
        let label = self.history.undo()?;
        self.last_resets.clear();
        self.thickness_was_mm = None;
        self.snapshot_changed();
        Some(label)
    }

    /// Steps forward one snapshot; the label of the step redone. Nothing
    /// while an operation's targets are being edited.
    pub fn redo(&mut self) -> Option<String> {
        if self.target_edit.is_some() {
            return None;
        }
        let label = self.history.redo()?;
        self.last_resets.clear();
        self.thickness_was_mm = None;
        self.snapshot_changed();
        Some(label)
    }

    /// The settings the last command reset because the post-processor it
    /// switched to cannot use them (functional spec, capability 62; the
    /// rule of `export --post`, [`dc_project::switch_post`]). Empty after
    /// any other command, an undo, a redo or an open.
    #[must_use]
    pub fn last_resets(&self) -> &[SettingReset] {
        &self.last_resets
    }

    /// Whether the Operations step's *Add twins* note was closed this
    /// session (twins-and-through capability 190).
    #[must_use]
    pub const fn add_twins_dismissed(&self) -> bool {
        self.add_twins_dismissed
    }

    /// Closes the *Add twins* note for the rest of the session.
    pub const fn dismiss_add_twins(&mut self) {
        self.add_twins_dismissed = true;
    }

    /// The operations whose plain depth went through at the thickness
    /// before the last change of it in the window and does not now, for
    /// the Stock step's list (twins-and-through capability 198). Empty
    /// after any other command, an undo, a redo or an open: a project read
    /// from a file has no old thickness to compare with.
    #[must_use]
    pub fn went_short(&self) -> Vec<crate::editor::depth::WentShort> {
        let Some(was_mm) = self.thickness_was_mm else {
            return Vec::new();
        };
        let now = self.history.current();
        let mut before = now.clone();
        before.stock.thickness_mm = Some(was_mm);
        crate::editor::depth::went_short(&before, now)
    }

    /// The label undo would report, for the Edit menu.
    #[must_use]
    pub fn undo_label(&self) -> Option<&str> {
        self.history.undo_label()
    }

    /// The label redo would report, for the Edit menu.
    #[must_use]
    pub fn redo_label(&self) -> Option<&str> {
        self.history.redo_label()
    }

    /// Whether there is a step to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Whether there is a step to redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// The history with its labels.
    #[must_use]
    pub fn history(&self) -> &LabelledHistory {
        &self.history
    }

    /// After the current snapshot changed: validate, re-digest, prune the
    /// selection, recompute dirty and the findings.
    fn snapshot_changed(&mut self) {
        let project = self.history.current();
        self.validation = dc_job::validation(project);
        let runnable = !self.validation.has_errors();
        self.generation.advance(project, runnable);
        self.selection.retain_existing(project);
        if let Some(id) = &self.editing
            && !project.operations.iter().any(|o| o.id() == id)
        {
            self.editing = None;
        }
        if let Some(id) = &self.previewed
            && !project.operations.iter().any(|o| o.id() == id)
        {
            self.previewed = None;
        }
        self.keep_to_side();
        self.refresh_dirty();
        self.refresh_artwork();
        self.refresh_findings();
        self.rebuild_scene();
    }

    /// Reads the artwork checks of the current snapshot's shapes
    /// ([`dc_job::checks::project`]), unless they are the shapes the
    /// checks were last read from: an edit that changes no shape (a
    /// depth typed, a tool picked) costs one digest and no check.
    fn refresh_artwork(&mut self) {
        let project = self.history.current();
        let digest = shapes_digest(project);
        if self.artwork_digest != Some(digest) {
            self.artwork = dc_job::checks::project(project);
            self.artwork_digest = Some(digest);
        }
    }

    /// Holds what is shown to the side shown (`crate::sides`): the top
    /// in a project with one side; the camera drawing the stock as that
    /// side has it, about the same point of the table; and the editor
    /// closed on an operation of the other side, which the list no
    /// longer shows.
    fn keep_to_side(&mut self) {
        let project = self.history.current();
        if !project.stock.sides.is_two() {
            self.face = dc_project::Face::Top;
        }
        crate::sides::turn_camera(&mut self.view.camera, project, self.face);
        let face = self.face;
        let other_side = |id: &OperationId| {
            project
                .operations
                .iter()
                .any(|op| op.id() == id && op.face() != face)
        };
        if self.editing.as_ref().is_some_and(other_side) {
            self.editing = None;
        }
        if self.previewed.as_ref().is_some_and(other_side) {
            self.previewed = None;
        }
    }

    /// Shows side `face` (`crate::sides`, [`App::set_face`]): what
    /// [`App::keep_to_side`] holds, and the Scene of that side.
    pub(crate) fn show_side(&mut self, face: dc_project::Face) {
        self.face = face;
        self.keep_to_side();
        self.rebuild_scene();
    }

    /// Builds the Scene of the current snapshot and results under the
    /// next revision.
    fn rebuild_scene(&mut self) {
        let revision = self.scene.revision().wrapping_add(1);
        // The runs of a result that stands are the old Scene's, shared.
        self.scene = Scene::rebuild(
            self.history.current(),
            &self.generation,
            revision,
            &self.scene,
            self.face,
        );
        self.refresh_marks();
    }

    /// Marks the targets the Viewport and the Design Tree show
    /// (capability 67): the draft of a target edit, else the hovered
    /// row's operation, else the one the editor shows. Called when one of
    /// those, the snapshot or a result changes; never per frame.
    fn refresh_marks(&mut self) {
        let project = self.history.current();
        let draft = self.target_edit.as_ref();
        let marked = draft
            .map(Editing::op)
            .or(self.previewed.as_ref())
            .or(self.editing.as_ref());
        let marks = marked.and_then(|id| {
            let (index, op) = project
                .operations
                .iter()
                .enumerate()
                .find(|(_, o)| o.id() == id)?;
            // The operation's one colour: its row's and its toolpath's.
            let colour = crate::operations::colour_at(index);
            let targets = match draft {
                Some(editing) => editing.targets().to_vec(),
                None => op.targets().to_vec(),
            };
            // A Photo V-Carve's target is its picture (capability 67).
            let picture = match op {
                Operation::PhotoVCarve(photo) => Some(photo.image.clone()),
                _ => None,
            };
            Some(TargetMarks {
                op: id.clone(),
                colour,
                targets,
                picture,
            })
        });
        self.scene.mark_targets(marks);
    }

    /// What the Viewport draws and picks from: rebuilt when the snapshot
    /// or a generation result changes, never for view state.
    #[must_use]
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// The Scene's operations re-read after a result, Stop or Regenerate
    /// all, under the next revision; its shapes are kept, since the
    /// snapshot did not change.
    fn refresh_scene_operations(&mut self) {
        let revision = self.scene.revision().wrapping_add(1);
        self.scene
            .refresh_operations(self.history.current(), &self.generation, revision);
        self.refresh_marks();
    }

    fn refresh_findings(&mut self) {
        self.findings = crate::warnings::merge(&self.validation, self.generation.findings());
        self.listed =
            crate::warnings::listed(self.history.current(), &self.strings, &self.findings);
    }

    /// What the session knows of the models' source files (phase 7,
    /// capability 137).
    #[must_use]
    pub fn links(&self) -> &crate::links::Links {
        &self.links
    }

    /// The links, for the shell to tell what a poll of the files found
    /// ([`crate::links::Links::seen`]). Not an undo step.
    pub fn links_mut(&mut self) -> &mut crate::links::Links {
        &mut self.links
    }

    /// The warnings of sources that have changed and not been taken
    /// (S27), in `check`'s words: what the Export step shows above its
    /// programs. They stop nothing: the programs are the project's.
    #[must_use]
    pub fn source_lines(&self) -> Vec<String> {
        crate::links::source_lines(&self.links, self.history.current())
    }

    /// What is selected.
    #[must_use]
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// Selects `selection`, less anything the project does not have:
    /// shapes and pictures, alone or together (capability 58b), placed
    /// tabs alone, or one operation. Not an undo step. Nothing while an
    /// operation's targets are being edited: a click there toggles a
    /// target ([`App::toggle_target`]).
    pub fn select(&mut self, selection: Selection) {
        if self.target_edit.is_some() {
            return;
        }
        self.selection = selection;
        self.selection.retain_existing(self.history.current());
        if let Selection::Operation(id) = &self.selection {
            self.editing = Some(id.clone());
        }
        self.refresh_marks();
    }

    /// The selected pictures, in selection order (capability 57; slice
    /// 15, #544): what the Pictures rows and the Viewport highlight, what
    /// Properties shows ([`crate::pictures::properties`]) and what *Add ▸
    /// Photo V-Carve* carves ([`crate::operations::add`]): the selection's
    /// [`Selection::Bitmaps`], or the pictures of a [`Selection::Mixed`]
    /// (capability 58b). Empty whenever tabs, an operation or shapes alone
    /// are selected.
    #[must_use]
    pub fn selected_pictures(&self) -> &[BitmapId] {
        self.selection.bitmaps()
    }

    /// Selects the pictures `ids`, less any the project does not have,
    /// and nothing else: the shapes, tabs or operation selected are
    /// dropped, while the editor keeps showing its operation. Not an undo
    /// step. Nothing while an operation's targets are being edited.
    pub fn select_pictures(&mut self, ids: Vec<BitmapId>) {
        self.select(Selection::of_bitmaps(ids));
    }

    /// A click on picture `id`, on its row in the Design Tree or on the
    /// Viewport ([`crate::viewport::pick::Hit::Bitmap`]): it alone, added
    /// with Shift, or in or out with Ctrl/⌘, the shapes selected staying
    /// with Shift and Ctrl/⌘ ([`Selection::clicked`]; capability 58b).
    pub fn click_picture(&mut self, id: &BitmapId, mode: ClickMode) {
        let next = self
            .selection
            .clicked(&crate::viewport::pick::Hit::Bitmap(id.clone()), mode);
        self.select(next);
    }

    /// The operation the editor shows, when one is (capability 66).
    #[must_use]
    pub fn editing(&self) -> Option<&OperationId> {
        self.editing.as_ref()
    }

    /// The current operation, which *Only the selected operation* draws
    /// alone: the one in the editor, or else the operation selected.
    /// Clicking an operation's row opens it in the editor and leaves the
    /// shapes selected (capability 67), so the editor, not the
    /// selection, says which operation the user is on.
    #[must_use]
    pub fn current_operation(&self) -> Option<&OperationId> {
        self.editing.as_ref().or(match &self.selection {
            Selection::Operation(id) => Some(id),
            _ => None,
        })
    }

    /// Shows operation `id` in the editor, or none; the shapes selected
    /// stay selected, and the operation's targets are marked on the
    /// Viewport and in the Design Tree (capability 67). Not an undo step.
    /// Nothing while an operation's targets are being edited.
    pub fn edit(&mut self, id: Option<OperationId>) {
        if self.target_edit.is_some() {
            return;
        }
        self.editing = id.filter(|id| {
            self.history
                .current()
                .operations
                .iter()
                .any(|o| o.id() == id)
        });
        // The editor shows an operation of the side shown: one of the
        // other side brings its side with it (a Warnings row's link).
        let face = self.editing.as_ref().and_then(|id| {
            let project = self.history.current();
            let op = project.operations.iter().find(|o| o.id() == id)?;
            (project.stock.sides.is_two() && op.face() != self.face).then(|| op.face())
        });
        if let Some(face) = face {
            let editing = self.editing.clone();
            self.show_side(face);
            self.editing = editing;
        }
        self.refresh_marks();
    }

    /// Marks operation `id`'s targets as a preview while the pointer is
    /// over its row in the list, or ends the preview (capability 67).
    /// View state.
    pub fn preview_targets(&mut self, id: Option<OperationId>) {
        let id = id.filter(|id| {
            self.history
                .current()
                .operations
                .iter()
                .any(|o| o.id() == id)
        });
        if self.previewed != id {
            self.previewed = id;
            self.refresh_marks();
        }
    }

    /// The operation whose targets are previewed
    /// ([`App::preview_targets`]).
    #[must_use]
    pub fn previewed(&self) -> Option<&OperationId> {
        self.previewed.as_ref()
    }

    /// Enters target editing on operation `id` (capability 67; the
    /// Targets row's *Edit*): the editor shows it, a draft of its targets
    /// is held, and until [`App::commit_targets`] or
    /// [`App::cancel_targets`] nothing is selected, run or undone.
    /// Returns whether the project has the operation.
    pub fn edit_targets(&mut self, id: &OperationId) -> bool {
        let Some(op) = self
            .history
            .current()
            .operations
            .iter()
            .find(|o| o.id() == id)
        else {
            return false;
        };
        self.target_edit = Some(Editing::of(op));
        self.editing = Some(id.clone());
        self.refresh_marks();
        true
    }

    /// Target editing's draft, while it is on.
    #[must_use]
    pub fn target_editing(&self) -> Option<&Editing> {
        self.target_edit.as_ref()
    }

    /// A click on shape `id` while target editing: in the draft or out of
    /// it, with its linked copies, which share what cuts them (phase 6,
    /// capability 127a). The marks follow; nothing is written.
    pub fn toggle_target(&mut self, id: &InstanceId) {
        // Construction geometry is no target (capability 100).
        if crate::operations::cuttable(self.project(), std::slice::from_ref(id)).is_empty() {
            return;
        }
        // A surface operation cuts models: a click on anything else is
        // refused, and the target-editing bar says why.
        let refusal = self.target_edit.as_ref().and_then(|editing| {
            let project = self.project();
            let op = project.operations.iter().find(|o| o.id() == editing.op())?;
            crate::editor::surface::accepts(project, self.strings(), op, std::slice::from_ref(id))
                .err()
                .map(|_| crate::editor::surface::not_a_model(project, self.strings(), id))
        });
        let copies = self.with_linked_copies(std::slice::from_ref(id));
        if let Some(editing) = self.target_edit.as_mut() {
            match refusal {
                Some(reason) => editing.refuse(reason),
                None => {
                    let remove = editing.targets().contains(id);
                    editing.boxed(&copies, remove);
                }
            }
            self.refresh_marks();
        }
    }

    /// A marquee over `ids` while target editing: each added to the
    /// draft with its linked copies, or with Alt held (`remove`) taken
    /// out of it with them.
    pub fn box_targets(&mut self, ids: &[InstanceId], remove: bool) {
        let mut ids = self.with_linked_copies(ids);
        // A marquee over a surface operation's models and the shapes
        // round them takes the models.
        let surface = self.target_edit.as_ref().is_some_and(|editing| {
            self.project().operations.iter().any(|o| {
                o.id() == editing.op()
                    && matches!(o, Operation::SurfaceRough(_) | Operation::SurfaceFinish(_))
            })
        });
        if surface {
            let project = self.project();
            ids.retain(|id| crate::editor::surface::is_model(project, id));
        }
        let ids = &ids;
        if let Some(editing) = self.target_edit.as_mut() {
            editing.boxed(ids, remove);
            self.refresh_marks();
        }
    }

    /// `ids` and then the linked copies of each that are not among them,
    /// less construction geometry.
    fn with_linked_copies(&self, ids: &[InstanceId]) -> Vec<InstanceId> {
        let project = self.project();
        let mut all = ids.to_vec();
        for id in ids {
            for copy in crate::command::linked_copies(project, id) {
                if !all.contains(&copy) {
                    all.push(copy);
                }
            }
        }
        crate::operations::cuttable(project, &all)
    }

    /// The fonts on hand: what the Text tool and a text's Properties
    /// offer (capability 91).
    #[must_use]
    pub const fn fonts(&self) -> &crate::fonts::Fonts {
        &self.fonts
    }

    /// Adds a font file the shell read (the user's fonts folder, or
    /// *Add font…*), and says what it is named.
    ///
    /// # Errors
    ///
    /// [`dc_text::TextError`] when the bytes are no font the app can
    /// read.
    pub fn add_font(
        &mut self,
        bytes: std::sync::Arc<[u8]>,
    ) -> Result<dc_project::FontRef, dc_text::TextError> {
        self.fonts.add(bytes)
    }

    /// *Done*: ends target editing and writes the draft as one undo step
    /// (*Set targets of "Panel"*), whose label is returned; `None` when
    /// the draft is what the operation targets, or target editing is off.
    ///
    /// # Errors
    ///
    /// [`CommandError::FieldRefused`] if the file refuses the record;
    /// target editing stays on, the draft as it was.
    pub fn commit_targets(&mut self) -> Result<Option<String>, CommandError> {
        let Some(editing) = self.target_edit.take() else {
            return Ok(None);
        };
        let command = match editing.command(self.history.current()) {
            Ok(command) => command,
            Err(e) => {
                self.target_edit = Some(editing);
                return Err(e);
            }
        };
        match command {
            Some(command) => match self.run(command) {
                Ok(label) => Ok(Some(label)),
                Err(e) => {
                    self.target_edit = Some(editing);
                    Err(e)
                }
            },
            None => {
                self.refresh_marks();
                Ok(None)
            }
        }
    }

    /// *Cancel*: ends target editing; the operation is as it was.
    pub fn cancel_targets(&mut self) {
        if self.target_edit.take().is_some() {
            self.refresh_marks();
        }
    }

    /// The eye of operation `id`'s row: its toolpath hidden or shown on
    /// the Viewport ([`View::hidden_ops`]). View state, not an undo step
    /// (acceptance 81).
    pub fn toggle_hidden(&mut self, id: &OperationId) {
        let hidden = &mut self.view.hidden_ops;
        if !hidden.remove(id) {
            hidden.insert(id.clone());
        }
    }

    /// The view settings.
    #[must_use]
    pub fn view(&self) -> &View {
        &self.view
    }

    /// The view settings, to change. Not an undo step.
    pub fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }

    /// Sets what the Viewport draws of a toolpath (the visibility card's
    /// toggles), in the view and in the preferences `gui.toml` keeps. View
    /// state: not an undo step, not in the file (acceptance 81).
    pub fn set_visibility(&mut self, visibility: Visibility) {
        self.view.visibility = visibility;
        self.prefs.visibility = visibility;
    }

    /// Sets how the Viewport colours toolpaths, in the view and in the
    /// preferences. View state, as [`App::set_visibility`].
    pub fn set_colour(&mut self, colour: ColourMode) {
        self.view.colour = colour;
        self.prefs.colour = colour;
    }

    /// The preferences.
    #[must_use]
    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    /// The preferences, to change. Not an undo step; the shell writes
    /// `gui.toml`.
    pub fn prefs_mut(&mut self) -> &mut Prefs {
        &mut self.prefs
    }

    /// The string table.
    #[must_use]
    pub fn strings(&self) -> &Strings {
        &self.strings
    }

    /// The current snapshot's id.
    #[must_use]
    pub fn snapshot(&self) -> SnapshotId {
        self.generation.snapshot()
    }

    /// The generation bookkeeping: results, staleness, what is finished.
    #[must_use]
    pub fn generation(&self) -> &Generation {
        &self.generation
    }

    /// What the worker should run next (see [`Generation::pending`]).
    #[must_use]
    pub fn pending(&self) -> Vec<Job> {
        self.generation.pending()
    }

    /// [`App::pending`], each job marked in flight so it is handed out once.
    pub fn take_pending(&mut self) -> Vec<Job> {
        self.generation.take_pending()
    }

    /// Whether [`dc_job::finish`] should run on [`App::finish_input`].
    #[must_use]
    pub fn needs_finish(&self) -> bool {
        self.generation.needs_finish()
    }

    /// Every enabled operation's runs for `finish`, once all are in.
    #[must_use]
    pub fn finish_input(&self) -> Option<Vec<EmitOp>> {
        self.generation.finish_input()
    }

    /// Stores a worker's result; ignored unless its snapshot is current.
    /// Returns whether it was kept.
    pub fn accept(&mut self, result: JobResult) -> bool {
        let kept = self.generation.accept(result);
        if kept {
            self.refresh_findings();
            self.refresh_scene_operations();
        }
        kept
    }

    /// The next work for the worker, marked handed out
    /// ([`Generation::next_work`]): the shell posts one at a time, so Stop
    /// has nothing queued to take back.
    pub fn next_work(&mut self) -> Option<Work> {
        self.generation.next_work()
    }

    /// Stop (capability 71): nothing pending, the running job's result
    /// dropped when it lands, the stale operations held until an edit
    /// changes them or Regenerate all.
    pub fn stop(&mut self) {
        self.generation.stop();
        self.refresh_scene_operations();
    }

    /// Regenerate all (capability 71): every enabled operation
    /// regenerates, whatever its result.
    pub fn regenerate_all(&mut self) {
        self.generation.regenerate_all();
        self.refresh_scene_operations();
    }

    /// Validation's, generation's and `finish`'s findings for the current
    /// snapshot, in the order `check` prints them: the errors, then the
    /// warnings, each in the order `build` finds them (validation, each
    /// operation in project order, the project-level checks, the export
    /// warnings). Each carries its tier, and its message is the one the
    /// app shows ([`crate::warnings::present`]: an operation, tool, shape
    /// or picture named, where the engine's text gives its id alone), so
    /// every place that shows a finding (a field's line, a row's hover,
    /// the status bar) reads as the Warnings drawer does.
    #[must_use]
    pub fn warnings(&self) -> &[Finding] {
        &self.listed
    }

    /// [`App::warnings`] as errors and warnings, each message the
    /// engine's own, as `check` prints it: what the drawer's *Copy*
    /// writes.
    #[must_use]
    pub fn findings(&self) -> &Findings {
        &self.findings
    }

    /// Validation of the current snapshot alone.
    #[must_use]
    pub fn validation(&self) -> &Findings {
        &self.validation
    }

    /// The artwork checks of the current snapshot's shapes (functional
    /// spec, capability 76; phase 3, 49a): the two `check` prints after
    /// its warnings, `shapes_overlap` and `feature_below_size`, in its
    /// words, the overlap with the shapes it names. The Warnings drawer
    /// lists them after the warnings, as `check` prints them, and they
    /// mark the Design step. Read again whenever a shape changes, so a
    /// move that ends an overlap takes its check away.
    #[must_use]
    pub fn artwork_checks(&self) -> &[Check] {
        &self.artwork
    }
}

/// A digest of what the artwork checks read of `project`: its instances
/// (each one's name, transform and visibility) and their definitions.
fn shapes_digest(project: &Project) -> u64 {
    let mut hash = Fnv::new();
    hash.put("instances", &project.instances);
    hash.put("definitions", &project.definitions);
    hash.0
}

/// Where each value is in `bytes`, when they are JSON text.
fn source_map(bytes: &[u8]) -> Option<SourceMap> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| SourceMap::parse(text).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_project::test_support::sample_project;

    #[test]
    fn a_new_app_is_clean_and_has_nothing_to_undo() {
        let app = App::new(sample_project(), Strings::default(), Prefs::default());
        assert!(!app.is_dirty());
        assert!(!app.can_undo());
        assert_eq!(app.selection(), &Selection::Nothing);
        assert_eq!(app.source(), None);
    }

    #[test]
    fn opening_bytes_that_are_not_a_project_keeps_the_current_one() {
        let mut app = App::new(sample_project(), Strings::default(), Prefs::default());
        let before = app.project().clone();
        assert!(app.open(b"not json", None).is_err());
        assert_eq!(app.project(), &before);
    }

    #[test]
    fn a_duplicate_becomes_the_selection() {
        let mut app = App::new(sample_project(), Strings::default(), Prefs::default());
        let first = app.project().instances.first().map(|i| i.id.clone());
        let Some(first) = first else {
            return;
        };
        app.run(Command::DuplicateInstances {
            ids: vec![first.clone()],
            link: crate::CopyLink::Linked,
        })
        .unwrap_or_default();
        let selected = app.selection().instances();
        assert_eq!(selected.len(), 1);
        assert_ne!(selected.first(), Some(&first));
    }
}
