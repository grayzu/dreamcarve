// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The window (`docs/specs/phase-4/design.md`, "Architecture → The
//! shell"; `docs/specs/phase-4/redesign.md`, "The window"; functional
//! spec, capabilities 50, 51 and 79): one [`Shell`] implementing
//! `eframe::App`, which owns the `dc_app::App` and every file, dialog and
//! preference write, and never holds project data of its own. Each frame
//! it shows the appearance the preference names (dark unless chosen
//! otherwise), answers the window's close button and dropped files, reads
//! the keyboard shortcuts, draws the header, the status bar, the rail,
//! the current step's panel, the Inspector and the Viewport, and then
//! runs what the widgets asked for.
//!
//! The work is five steps ([`dc_app::steps`]): the shell holds which one
//! is current. A newly opened project starts on its first step that is
//! not complete; after that the step the user picks stays.
//!
//! Generation runs on the [`Worker`] thread (slice 9, #538): each frame
//! first hands the results it finished to `dc_app::App::accept`, and last
//! posts the next piece of work once the frame's edits have settled. The
//! UI thread never runs a generator.
//!
//! Files are read and written on the UI thread: a `.dcv` is small, and the
//! progress sheet the design gives slow disks arrives with export (slice
//! 18), the first job that can be large. A picture is the exception: it
//! is decoded on a thread of its own ([`PictureOpening`]), since a
//! camera's JPEG takes longer than a frame, and the Add picture sheet
//! opens when it lands.
//!
//! A file dropped on the window does what its kind's command does
//! (`dc_app::import::FileKind`, capabilities 51, 55 and 56): a `.dcv`
//! opens, through the unsaved-changes sheet when there are changes; a
//! drawing opens the Add drawing sheet and a picture the Add picture
//! sheet, each over the open project.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

use dc_app::import::{Dropped, FileKind, ModelImport, PictureImport, Purpose};
use dc_app::onboarding::Thumbnail;
use dc_app::steps::{self, Step};
use dc_app::{App, Command, Prefs, SnapshotId, StrKey, Strings};
use dc_job::EstimateConfig;
use dreamcarve_shell::{GuiPrefs, Paths, StagedFile, commit_all, config, gui_prefs};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, Rect, Vec2, ViewportCommand};

use crate::keyboard::{self, Command as Shortcut};
use crate::shell::dialogs::{Ask, Dialogs, Reply};
use crate::shell::focus::{self, Region};
use crate::shell::reach_worker::ReachWorker;
use crate::shell::sim_worker::SimWorker;
use crate::shell::worker::{self, Worker};
use crate::shell::{files, header, rail, status, theme};
use crate::sim::{SimAct, SimFrame, SimView};
use crate::{panels, sim, viewport};

/// The quick starts' example projects (functional spec, capability 79).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Example {
    /// The phase 1 coaster as the quick start "From SVG to G-code in the
    /// app" finishes it, `tests/fixtures/coaster.dcv`: ready to look
    /// round, like the other two (the testers of 0.6.0-alpha.1 opened it
    /// to six errors).
    Coaster,
    /// The phase 2 plaque, `tests/fixtures/plaque.dcv`.
    Plaque,
    /// The phase 3 sign, `tests/fixtures/sign.dcv`.
    Sign,
    /// The phase 7 relief, `tests/fixtures/relief.dcv`: a project with a
    /// model in it (functional spec, capability 154).
    Relief,
}

impl Example {
    /// Every example, in the start screen's order.
    pub const ALL: [Self; 4] = [Self::Coaster, Self::Plaque, Self::Sign, Self::Relief];

    /// Its name on its card.
    pub(crate) const fn name(self) -> StrKey {
        match self {
            Self::Coaster => StrKey::AppEmptyCoaster,
            Self::Plaque => StrKey::AppEmptyPlaque,
            Self::Sign => StrKey::AppEmptySign,
            Self::Relief => StrKey::AppEmptyRelief,
        }
    }

    /// The one line saying what it teaches.
    pub(crate) const fn teaches(self) -> StrKey {
        match self {
            Self::Coaster => StrKey::AppEmptyCoasterTeaches,
            Self::Plaque => StrKey::AppEmptyPlaqueTeaches,
            Self::Sign => StrKey::AppEmptySignTeaches,
            Self::Relief => StrKey::AppEmptyReliefTeaches,
        }
    }

    /// The saved project behind it.
    const fn dcv(self) -> &'static [u8] {
        match self {
            Self::Coaster => COASTER_DCV,
            Self::Plaque => PLAQUE_DCV,
            Self::Sign => SIGN_DCV,
            Self::Relief => RELIEF_DCV,
        }
    }

    /// Its thumbnail, drawn from the example's own shapes (capability
    /// 79). An example that cannot be read has an empty one; opening it
    /// says why.
    fn thumbnail(self) -> Thumbnail {
        let project = dc_project::load(self.dcv())
            .map(|loaded| loaded.project)
            .ok();
        project.map_or_else(Thumbnail::default, |project| {
            dc_app::onboarding::thumbnail(&project)
        })
    }
}

/// The coaster the phase 4 quick start builds.
const COASTER_DCV: &[u8] = include_bytes!("../../../../tests/fixtures/coaster.dcv");
/// The plaque the phase 2 quick start builds.
const PLAQUE_DCV: &[u8] = include_bytes!("../../../../tests/fixtures/plaque.dcv");
/// The sign the phase 3 quick start builds.
const SIGN_DCV: &[u8] = include_bytes!("../../../../tests/fixtures/sign.dcv");
/// The relief of phase 7: a small model on its stock, ready to look at.
const RELIEF_DCV: &[u8] = include_bytes!("../../../../tests/fixtures/relief.dcv");

/// A page of the published book that Help opens (capability 79).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BookPage {
    /// Help ▸ Quick Start: "From SVG to G-code in the app".
    QuickStart,
    /// Help ▸ Keyboard Shortcuts: the Keyboard chapter.
    Keyboard,
    /// Help ▸ User Guide: the book's front page.
    Front,
}

impl BookPage {
    /// Where the page is published: under the book's root, at the path
    /// mdBook gives the chapter's source file.
    pub(crate) const fn url(self) -> &'static str {
        match self {
            Self::QuickStart => "https://grayzu.github.io/dreamcarve/quick-start/app.html",
            Self::Keyboard => "https://grayzu.github.io/dreamcarve/user-guide/keyboard.html",
            Self::Front => "https://grayzu.github.io/dreamcarve/",
        }
    }
}

/// The smallest window that holds the rail, the step panel, the Viewport
/// and the Inspector at their minimum widths (functional spec, capability
/// 50; `redesign.md`, "The window"): in a narrower one the Inspector lies
/// over the Viewport.
pub const MIN_WINDOW: Vec2 = egui::vec2(1280.0, 768.0);

/// How the shell starts.
pub struct Options {
    /// The config directory holding `gui.toml`; `None` when it cannot be
    /// found, and then preferences are not saved.
    pub config: Option<Paths>,
    /// A project to open at once (`--open`, or the OS's file association).
    pub open: Option<PathBuf>,
    /// The file dialogs.
    pub dialogs: Box<dyn Dialogs>,
    /// The file system as the models' links see it (phase 7):
    /// [`super::links::NativeSources`] in the app.
    pub sources: std::sync::Arc<dyn super::links::Sources>,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("config", &self.config)
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

/// The last frame's layout: each region's card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    /// The rail.
    pub rail: egui::Rect,
    /// The step panel; `None` while View ▸ Step Panel is off.
    pub step_panel: Option<egui::Rect>,
    /// The Inspector; `None` while the step has nothing selected. In a
    /// window narrower than [`MIN_WINDOW`] it lies over the Viewport.
    pub inspector: Option<egui::Rect>,
    /// The Viewport.
    pub viewport: egui::Rect,
    /// The Warnings drawer, a card over the Viewport's bottom; `None`
    /// while it is closed.
    pub drawer: Option<egui::Rect>,
    /// The window's size.
    pub window: Vec2,
}

/// Something a widget or shortcut asked for this frame, run after the
/// frame is drawn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Action {
    New,
    Open,
    OpenRecent(PathBuf),
    OpenExample(Example),
    Save,
    SaveAs,
    ImportDrawing,
    /// File ▸ New from drawing… (capability 51).
    NewFromDrawing,
    /// Something the Import drawing sheet asked for.
    ImportSheet(panels::import::Request),
    /// File ▸ Add Picture to Project…, the Design step's *Add picture*
    /// (capability 56).
    ImportPicture,
    /// File ▸ New Project from Picture…, the start screen's *New from
    /// picture…* (capability 51).
    NewFromPicture,
    /// Something the Add picture sheet asked for.
    PictureSheet(panels::picture::Request),
    /// File ▸ Add Model to Project…, the Design step's *Add model*
    /// (phase 7, capability 128).
    ImportModel,
    /// File ▸ New Project from Model…, the start screen's *New from
    /// model…*.
    NewFromModel,
    /// Something the model sheet asked for.
    ModelSheet(panels::model::Request),
    /// The change line and a model's Source (phase 7, slice 14).
    Links(super::links::Request),
    Undo,
    Redo,
    Quit,
    /// Fit the stock to the visible shapes with this margin, mm.
    FitStock {
        margin_mm: f64,
    },
    SetTheme(dc_app::Theme),
    /// Open this step (a rail button, View ▸ Go to, Ctrl 1 to 5).
    GoTo(Step),
    /// The header's *Continue*: the next step that is not complete.
    Continue,
    /// View ▸ Step Panel: the step panel shown or hidden.
    ToggleStepPanel,
    /// The Inspector's close button: what it edits is no longer selected.
    CloseInspector,
    PruneRecent,
    /// Help's first three rows: a page of the book, in the browser.
    OpenBook(BookPage),
    About,
    Answer(Answer),
    /// Project ▸ Project Settings…: the Stock step, where the project's
    /// units, stock and origin are (capability 60).
    ShowProject,
    /// A panel section opened or closed, kept in `gui.toml`.
    /// A section opened by the app, to show what it holds (a group with
    /// a located finding, the editor's): remembered as
    /// [`Action::SetSection`] is, but not the user changing a preference.
    RevealSection(String),
    SetSection {
        name: String,
        open: bool,
    },
    /// Run a command on the project; a refusal goes to the status bar.
    Run(Box<Command>),
    /// An Arrange action on the selection (the Inspector's group, the
    /// Arrange menu, R, Shift R, Ctrl Shift H, Ctrl Shift V; #617): its
    /// command runs on the unlocked shapes, and the status bar names the
    /// locked ones, or says why nothing could turn.
    Arrange(dc_app::arrange::Action),
    /// Rename a shape in its Design Tree row (F2, the context menu's
    /// *Rename*; #617).
    Rename(dc_project::InstanceId),
    /// Rename a picture in its Design Tree row (F2, its menu's *Rename*).
    RenamePicture(dc_project::BitmapId),
    /// Arrange ▸ Rotate…: the Arrange group's Rotate popover opened, on
    /// the Design step where the group is (#617).
    OpenRotate,
    /// Show a refusal in the status bar.
    Refused(String),
    /// Open the Tool Library sheet.
    OpenLibrary,
    /// *Add from library…* in an operation's tool picker: the Tool
    /// Library, where a tool added to the project is chosen for the
    /// picker at `key` of operation `op` too.
    OpenLibraryFor {
        /// The operation.
        op: dc_project::OperationId,
        /// The picker's key in the operation's record.
        key: String,
    },
    /// Something the Tool Library sheet asked for.
    Library(panels::library::Request),
    /// Copy a project tool into the library.
    SaveToLibrary(dc_project::ToolId),
    /// The Viewport's camera after this frame's pan or zoom.
    SetCamera(dc_app::Camera),
    /// A click or marquee on the Viewport chose this selection.
    Select(dc_app::Selection),
    /// Fit the Viewport to the stock and shapes (F).
    FitView,
    /// Fit the Viewport to the selection (Shift F).
    ZoomToSelection,
    /// Clear the selection (Escape).
    ClearSelection,
    /// Open or close the Warnings drawer (the status bar's counts, View ▸
    /// Warnings).
    ToggleWarnings,
    /// Open the Warnings drawer (the Simulate step's *Show*, beside the
    /// operations an error left out).
    OpenWarnings,
    /// Put `check`'s text on the clipboard (the drawer's *Copy*).
    CopyWarnings,
    /// Open the Warnings drawer at this operation's carve note (the
    /// status bar's message cell, capability 76a).
    ShowNote(dc_project::OperationId),
    /// Open the Warnings drawer at this finding's row, selected and
    /// scrolled into view (a click on a field's problem glyph, capability
    /// 66): the reverse of a row's trip to its field.
    ShowFinding(dc_app::warnings::RowKey),
    /// Stop generation (the status bar's *Stop*).
    StopGeneration,
    /// Regenerate every operation (the status bar's *Regenerate all*,
    /// offered after Stop).
    RegenerateAll,
    /// Open a page of the book (a warning code's chapter entry).
    OpenUrl(String),
    /// What the Viewport draws of a toolpath (the toolpath view's
    /// toggles): view state, kept in `gui.toml`.
    SetVisibility(dc_app::Visibility),
    /// How the Viewport colours toolpaths (the toolpath view's colour
    /// mode).
    SetColour(dc_app::ColourMode),
    /// The Simulate step's transport or camera (a key, a menu row, a row
    /// of its panel; phase 6, capabilities 111, 113 and 114).
    Sim(SimAct),
    /// The Simulate step's preferences: Quality, Colour, Layers, the
    /// uncut material switch and its threshold, kept in `gui.toml`.
    SetSimPrefs(dc_app::sim::SimPrefs),
    /// The board the Simulate step shows, with an Inlay (capability 118).
    SetSimBoard(dc_project::Board),
    /// Abandon the simulation being made (the status bar's *Stop*).
    StopSimulation,
    /// Make the simulation Stop held, or one that could not be made.
    SimulateAgain,
    /// Open every operation's eye (the toolpath view's *Show all*).
    ShowAllToolpaths,
    /// Close every operation's eye (the toolpath view's *Hide all*).
    HideAllToolpaths,
    /// Show an operation in the editor (its row clicked).
    EditOperation(dc_project::OperationId),
    /// The side switch (two-sided functional spec, capability 156): look
    /// at this side of a two-sided project. View state, not an undo
    /// step.
    ShowSide(dc_project::Face),
    /// The Simulate step's playback is in this side's part of a
    /// two-sided job (capability 166): the side switch follows the
    /// timeline. View state, as [`Action::ShowSide`] is, and nothing is
    /// asked of the playback.
    FollowSide(dc_project::Face),
    /// A shape clicked on the Viewport on the Operations step: the
    /// operation that cuts it in the editor, its row scrolled into view,
    /// or the editor closed when none does.
    EditForShape(Option<dc_project::OperationId>),
    /// *Add ▸ kind* on these shapes, or for a Photo V-Carve on the
    /// picture among `pictures`, from the Operations step or the Design
    /// Tree.
    AddOperation {
        kind: dc_app::operations::Kind,
        targets: Vec<dc_project::InstanceId>,
        pictures: Vec<dc_project::BitmapId>,
    },
    /// *Add ▸ kind on both sides* on these shapes (twins-and-through
    /// capability 190): the operation on the side shown and its twin.
    AddOnBothSides {
        kind: dc_app::operations::Kind,
        targets: Vec<dc_project::InstanceId>,
    },
    /// The *Add twins* note's close button: hidden for the session.
    DismissAddTwins,
    /// An operation row's eye: its toolpath hidden or shown (view state).
    ToggleOperationHidden(dc_project::OperationId),
    /// A Warnings row was clicked: what it names selected, and the step
    /// that edits it opened.
    OpenRow {
        selection: Option<dc_app::Selection>,
        op: Option<dc_project::OperationId>,
        field: Option<String>,
        /// Where on the stock the row is, framed on the Viewport.
        at_mm: Option<dc_geometry::Point>,
    },
    /// *Place tabs* on a Profile (the editor's button, the operation's
    /// menu): its request placed, what placing found in the Warnings
    /// panel (#546).
    PlaceTabs(dc_project::OperationId),
    /// *Place tabs* on the loose part's error (two-sided functional spec,
    /// capability 164; slice 34): the model selected and the Tab tool
    /// armed on the Design step, where its outline is.
    PlaceModelTabs(dc_project::InstanceId),
    /// A click on an operation's cut in the Viewport (#576): the
    /// operation in the editor, the Operations step open, its row
    /// scrolled into view. The shape selection stays.
    ShowOperation(dc_project::OperationId),
    /// The Targets row's *Edit*: target editing on this operation (#619;
    /// capability 67).
    EditTargets(dc_project::OperationId),
    /// A click on a shape or its Design Tree row in target editing: in
    /// the draft or out of it.
    ToggleTarget(dc_project::InstanceId),
    /// A marquee in target editing: these shapes added to the draft, or
    /// with Alt held taken out of it.
    BoxTargets {
        ids: Vec<dc_project::InstanceId>,
        remove: bool,
    },
    /// The target-editing bar's *Done* (Enter): the draft as one step.
    CommitTargets,
    /// The target-editing bar's *Cancel* (Escape).
    CancelTargets,
    /// Open the toolpath view's popover (View ▸ Toolpaths…, capability
    /// 79a), as the Viewport's *Layers* button does.
    OpenToolpaths,
    /// Something the Export step asked for: the header's *Export G-code*
    /// among them (#547). File ▸ Export G-code… and ⌘E open the step.
    Export(panels::export::Request),
    /// Save the last export's setup sheet (the result's footer, File ▸
    /// Save Setup Sheet…; capability 77b).
    SaveSetupSheet,
    /// Arm a Viewport tool (its button in the pill, its key, the Draw
    /// menu; phase 5, capability 81). Any tool but Select opens the
    /// Design step.
    Arm(dc_app::Tool),
    /// Something the armed tool is told: where the pointer is, a click,
    /// a key, a size typed in the tool bar (capabilities 81 and 83).
    Tool(dc_app::tool::Event),
    /// The snapping preferences (View ▸ Snapping, ⇧S; capability 82).
    SetSnap(dc_app::SnapSettings),
    /// Turn a group's name into a field in its Design Tree row (its
    /// menu's *Rename*; capability 99).
    RenameGroup(dc_project::GroupId),
    /// *Add font…* in a Font list (capability 91): asks for a `.ttf` or
    /// `.otf`, copies it to the user's fonts folder and sets the text in
    /// it.
    AddFont,
    /// A change to the selected text's sizes, from Properties.
    EditText(dc_app::text::TextEdit),
    /// Whether Align aligns to the stock whatever is selected (the
    /// Properties panel's switch, Arrange ▸ Align ▸ To Stock; capability
    /// 98a).
    SetAlignToStock(bool),
    /// Whether Weld, Subtract and Intersect keep every selected shape but
    /// the first (Shape ▸ Keep Tool Shapes; capability 95).
    SetKeepToolShapes(bool),
    /// Whether copies are linked copies (Sketch options, Shape ▸ Linked
    /// Copies; phase 6, capability 127a).
    SetLinkedCopies(bool),
    /// Whether the shapes drawn next are construction geometry (the
    /// Sketch options; capability 100).
    SetDrawingConstruction(bool),
    /// A command of the tool strip's modify section, from its group's
    /// button or list: held by its group and done.
    Modify(dc_app::tool::Modify),
    /// Choose the point of a selection's box that a resize, a turn and a
    /// flip are made about (`dc_app::origin`).
    SetOrigin(dc_app::origin::Origin),
    /// Edit ▸ Cut: the selected shapes to the clipboard and out of the
    /// project (capability 98).
    Cut,
    /// Edit ▸ Copy: the selected shapes to the clipboard.
    Copy,
    /// Edit ▸ Paste: the clipboard's shapes, where [`PasteAt`] says.
    Paste(PasteAt),
    /// The snap grid's spacing, mm, or `None` for the automatic one
    /// (View ▸ Grid ▸ Spacing; capability 82a).
    SetGridSpacing(Option<f64>),
    /// The Post-processor section's *Use for new projects* (capability
    /// 51a): the project's controller and settings become what a new
    /// project starts with.
    UseForNewProjects,
}

/// Where a paste puts its shapes (capability 98).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PasteAt {
    /// Under the pointer when it is over the Viewport, else as
    /// [`PasteAt::Offset`]: the key.
    Pointer,
    /// With their middle at this point of the project, mm: the Viewport's
    /// context menu, where it was opened.
    Point(dc_geometry::Point),
    /// 10 mm off where they were copied from: the Edit menu, a Design
    /// Tree row's menu.
    Offset,
}

impl Action {
    /// [`Action::Run`] of `command`.
    pub(crate) fn run(command: Command) -> Self {
        Self::Run(Box::new(command))
    }

    /// Whether the action still runs in target editing (capability 67:
    /// "nothing else can be selected or moved"): the mode's own and the
    /// camera's. Every other is dropped, whatever raised it.
    const fn in_target_editing(&self) -> bool {
        matches!(
            self,
            Self::ToggleTarget(_)
                | Self::BoxTargets { .. }
                | Self::CommitTargets
                | Self::CancelTargets
                | Self::SetCamera(_)
                | Self::FitView
                | Self::Refused(_)
        )
    }
}

/// The unsaved-changes sheet's answers (`experience.md`, section 8,
/// "Destructive actions").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Save,
    /// *Don't Save*: go ahead, losing the changes.
    DontSave,
    Cancel,
}

/// What waits on the unsaved-changes sheet.
#[derive(Debug, Clone, PartialEq)]
enum Pending {
    Close,
    New,
    Open,
    OpenPath(PathBuf),
    Example(Example),
    NewFromDrawing,
    NewFromPicture,
    NewFromModel,
    /// A `.dcv` dropped on the window.
    Dropped(PathBuf),
}

/// What the import thread hands back.
enum Landed {
    /// A picture, decoded: the Add picture sheet's model.
    Picture(PictureImport),
    /// A model's file, read and parsed: the model sheet's model.
    Model(Box<ModelImport>),
    /// The file could not be read: why.
    Failed(String),
}

/// A picture being decoded on its own thread, for the Add picture sheet
/// to open over when it lands, or a model's file being read and parsed
/// there for the model sheet (phase 7). Decoding and parsing are
/// `dc-import`'s, as `image add` and `model add` do them; a large PNG, a
/// camera's JPEG or a mesh of a million triangles takes longer than a
/// frame, so the window never waits for it.
struct PictureOpening {
    /// Where the file is.
    path: PathBuf,
    /// The sheet's model, once decoded.
    decoded: Receiver<Landed>,
    /// What the status bar says meanwhile, taken back when it lands.
    reading: String,
}

/// The scrim over the whole window while a file dialog is open (#731):
/// it takes the pointer, so nothing under it is clicked or dragged.
fn dialog_scrim(ctx: &egui::Context) {
    egui::Area::new(egui::Id::unique("file_dialog_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            let rect = ctx.content_rect();
            ui.allocate_rect(rect, egui::Sense::click_and_drag());
            let scrim = theme::Palette::current(ui).scrim;
            ui.painter().rect_filled(rect, 0.0, scrim);
        });
}

/// What a file dialog's answer is for: the rest of the command that
/// asked, run when the answer lands ([`Shell::answered`]).
#[derive(Debug, Clone, PartialEq)]
enum Then {
    /// Open the project chosen.
    OpenProject,
    /// Save the project there, then go on with what waited on the
    /// unsaved-changes sheet, if anything did.
    SaveProject(Option<Pending>),
    /// Open the Import drawing sheet on the drawing chosen.
    OpenDrawing(Purpose),
    /// Open the Add picture sheet on the picture chosen.
    OpenPicture(Purpose),
    /// Add the font chosen.
    AddFont,
    /// Show the review of the tool library chosen.
    ImportLibrary,
    /// Export the tool library there.
    ExportLibrary,
    /// Export to the folder chosen, or only choose it.
    ExportFolder {
        /// Run the export once the folder is chosen.
        export: bool,
    },
    /// Write the last export's setup sheet there.
    SaveSetupSheet,
    /// Open the model sheet on the model chosen (phase 7): *Add model*,
    /// *New from model…* and the sheet's *Choose…*.
    OpenModel(Purpose),
    /// Point this model at the file chosen (phase 7, *Relink…*).
    Relink(dc_project::ModelId),
    /// Update this model from the file chosen (phase 7, *Update from
    /// file…*).
    UpdateFrom(dc_project::ModelId),
}

/// A file dialog open on a thread of its own, and what its answer is
/// for. While one is open the window runs no action (#731).
struct Asking {
    then: Then,
    answer: Receiver<Option<PathBuf>>,
}

/// The app's window.
pub struct Shell {
    app: App,
    config: Option<Paths>,
    dialogs: Box<dyn Dialogs>,
    /// `gui.toml` as last read or written.
    written: GuiPrefs,
    /// The action the unsaved-changes sheet is asking about.
    sheet: Option<Pending>,
    /// The Tool Library sheet, while open.
    library: Option<panels::library::Sheet>,
    /// The Import drawing sheet, while open.
    import: Option<panels::import::Sheet>,
    /// The Add picture sheet, while open.
    picture: Option<panels::picture::Sheet>,
    /// The picture being decoded for that sheet, or the model being read
    /// for the model sheet, until it lands.
    picture_opening: Option<PictureOpening>,
    /// The model sheet, while open (phase 7).
    model: Option<panels::model::Sheet>,
    /// The watch on the files the models were read from (phase 7).
    links: super::links::Poller,
    /// The file dialog open, if one is.
    asking: Option<Asking>,
    /// The Export step's choices, plan and last result, for the project
    /// that is open (#547).
    export: panels::export::Export,
    /// The setup sheet of this project's last export, for File ▸ Save
    /// Setup Sheet… (capability 77b); gone when another project opens.
    setup_sheet: Option<panels::export::SetupSheet>,
    /// `config.toml`'s `[estimate]`: the estimates' settings, as the CLI
    /// reads them (capability 78).
    estimate: EstimateConfig,
    /// The start screen's example thumbnails, built when it first shows
    /// and kept: never per frame.
    thumbnails: Vec<(Example, Thumbnail)>,
    /// The recent files the start screen lists: the preference's list as
    /// last looked at, and those of it that exist. Looked at when the
    /// list changes, never per frame.
    recent: (Vec<PathBuf>, Vec<PathBuf>),
    /// The status bar's last message.
    message: Option<String>,
    layout: Layout,
    /// The step whose panel shows (capability 50).
    step: Step,
    /// The steps' states as the rail marks them: the project's, with a
    /// mark held while toolpaths regenerate ([`steps::settle`]).
    states: steps::States,
    /// How many of the notes in the Warnings panel are an importer's
    /// warnings about a drawing: the Design step's mark.
    import_warnings: usize,
    /// The snapshot the last export wrote: the Export step is complete
    /// while it is the current one.
    exported: Option<SnapshotId>,
    /// [`App::replaced`] as last seen, to tell a newly opened project.
    seen_project: Option<u64>,
    /// The title last sent to the window.
    title: String,
    close_allowed: bool,
    /// The Viewport's gestures and layer caches.
    viewport: viewport::ViewportState,
    /// The Simulate step's view: its camera, playback and renderer
    /// (phase 6).
    sim: SimView,
    /// The simulation thread.
    sim_worker: SimWorker,
    /// What a Surface Rough could not reach, worked out off this thread
    /// (rest-rough addendum, capability 246).
    reach_worker: ReachWorker,
    /// The tool library as last read, for the bits *Add rest rough*
    /// offers (capability 245): read when the window opens and when the
    /// Tool Library sheet closes.
    tool_library: Option<dc_library::Library>,
    /// The generation thread.
    worker: Worker,
    /// Whether the Warnings drawer is open.
    warnings_open: bool,
    /// The carve note the drawer scrolls to in the next frame it draws.
    note_target: Option<dc_project::OperationId>,
    /// The drawer row a field's problem glyph opened the drawer at: it
    /// shows selected until a row is clicked or the drawer closes.
    finding: Option<dc_app::warnings::RowKey>,
    /// Whether the drawer scrolls to [`Self::finding`] in the next frame
    /// it draws: once, when the glyph is clicked.
    finding_scroll: bool,
    /// Where the keyboard focus was after the last frame (#548).
    focus: focus::Shown,
    /// Whether `gui.toml` is there and could not be read
    /// (`gui_prefs::Loaded::unread`), and the user has changed no
    /// preference since: the defaults are in use, the Warnings drawer
    /// says so as a hint, and nothing is written over the file, which may
    /// be a typo away from the user's settings ([`Shell::persist`]).
    prefs_held: bool,
    /// Whether the user changed a layout preference this session (a
    /// section's header, the step panel's toggle, a panel's width
    /// dragged): what the record's own difference cannot tell from the
    /// app's bookkeeping.
    prefs_touched: bool,
}

impl std::fmt::Debug for Shell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shell")
            .field("source", &self.app.source())
            .field("layout", &self.layout)
            .finish_non_exhaustive()
    }
}

impl Shell {
    /// The shell on a new project, with the preferences in
    /// `options.config` and the project `options.open` opened. A
    /// `gui.toml` that cannot be read is the defaults and a note in the
    /// status bar, never a refusal to start (design, "Preferences").
    ///
    /// # Errors
    ///
    /// [`dc_app::CommandError::PostProcessor`] when the bundled grblHAL
    /// definition a new project names cannot be read, which no release
    /// ships.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        options: Options,
    ) -> Result<Self, dc_app::CommandError> {
        let mut message = None;
        // Why the preferences file is there and not in use, when it is.
        let mut unread = None;
        let written = match &options.config {
            Some(paths) => {
                let loaded = gui_prefs::load(paths);
                message = loaded.notes.first().cloned();
                unread = loaded.unread;
                loaded.prefs
            }
            None => GuiPrefs::default(),
        };
        let prefs = files::prefs_from_file(&written);
        // `config.toml`'s `[estimate]`, as the CLI reads it for the
        // printed estimates (capability 78); unreadable is the defaults
        // and a note.
        let estimate = match options.config.as_ref().map(config::load_from) {
            Some(Ok(config)) => config.estimate,
            Some(Err(e)) => {
                message = Some(e.to_string());
                EstimateConfig::default()
            }
            None => EstimateConfig::default(),
        };
        let (worker, failed) = Worker::spawn(estimate);
        if let Some(e) = failed {
            message = Some(e.to_string());
        }
        let (sim_worker, failed) = SimWorker::spawn(estimate);
        if let Some(e) = failed {
            message = Some(e.to_string());
        }
        theme::apply(&cc.egui_ctx, prefs.theme);
        if let Some(render_state) = cc.wgpu_render_state.as_ref() {
            viewport::renderer::install(render_state);
        }
        let first = App::new_project_on(prefs.new_project_post()?);
        let mut app = App::new(first, Strings::english(), prefs);
        // The fonts the user has added (capability 91). One that cannot
        // be read is passed by: the bundled fonts are always there.
        if let Some(paths) = options.config.as_ref() {
            for path in dreamcarve_shell::fonts::list(paths) {
                if let Ok(bytes) = dreamcarve_shell::fonts::read(&path) {
                    let _ = app.add_font(std::sync::Arc::from(bytes.as_slice()));
                }
            }
        }
        let export =
            panels::export::Export::new(&app, dreamcarve_shell::clock::today_utc(), estimate);
        let mut shell = Self {
            app,
            config: options.config,
            dialogs: options.dialogs,
            written,
            sheet: None,
            library: None,
            import: None,
            picture: None,
            picture_opening: None,
            model: None,
            links: super::links::Poller::new(options.sources),
            asking: None,
            export,
            setup_sheet: None,
            estimate,
            thumbnails: Vec::new(),
            recent: (Vec::new(), Vec::new()),
            message,
            layout: Layout {
                rail: egui::Rect::NOTHING,
                step_panel: None,
                inspector: None,
                viewport: egui::Rect::NOTHING,
                drawer: None,
                window: Vec2::ZERO,
            },
            step: Step::Design,
            states: steps::States::default(),
            import_warnings: 0,
            exported: None,
            seen_project: None,
            title: String::new(),
            close_allowed: false,
            viewport: viewport::ViewportState::default(),
            sim: SimView::new(cc.wgpu_render_state.as_ref()),
            sim_worker,
            reach_worker: ReachWorker::new(cc.egui_ctx.clone()),
            tool_library: None,
            worker,
            warnings_open: false,
            note_target: None,
            finding: None,
            finding_scroll: false,
            focus: focus::Shown::default(),
            prefs_held: unread.is_some(),
            prefs_touched: false,
        };
        shell.read_tool_library();
        shell.viewport.fit_on_next_frame();
        let opened = options.open.is_none_or(|path| shell.open_path(&path));
        // Said once, where it is seen: the status bar's message, which a
        // project opened at start would replace with *Opened …* (a file
        // that did not open keeps its own message), and a hint in the
        // Warnings drawer for as long as the file is left alone.
        if let Some(reason) = unread {
            let said = shell
                .strings()
                .fmt(StrKey::AppMessagePrefsUnread, &[("reason", &reason)]);
            if opened {
                shell.message = Some(said.clone());
            }
            shell.app.set_hints(vec![said]);
        }
        Ok(shell)
    }

    /// The application state.
    #[must_use]
    pub fn app(&self) -> &App {
        &self.app
    }

    /// The operations whose toolpaths the Viewport drew in the last
    /// frame, bottom first: what an operation's eye, *Show all*, *Hide
    /// all* and *Only the selected operation* change.
    #[must_use]
    pub fn drawn_toolpaths(&self) -> &[dc_project::OperationId] {
        self.viewport.drawn()
    }

    /// The step whose panel shows.
    #[must_use]
    pub fn step(&self) -> Step {
        self.step
    }

    /// The steps' states as the rail marks them.
    #[must_use]
    pub fn step_states(&self) -> steps::States {
        self.states
    }

    /// The start screen's example cards' thumbnails, in the cards' order:
    /// empty until the screen first shows.
    #[must_use]
    pub fn example_thumbnails(&self) -> &[(Example, Thumbnail)] {
        &self.thumbnails
    }

    /// The application state, to change.
    pub fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }

    /// Whether the generation thread is running a piece of work, kept or
    /// not.
    #[must_use]
    pub fn worker_busy(&self) -> bool {
        self.worker.busy()
    }

    /// Whether what a Surface Rough could not reach is being worked out,
    /// or is asked for and not yet in (rest-rough addendum, capability
    /// 246).
    #[must_use]
    pub fn reach_busy(&self) -> bool {
        self.reach_worker.busy() || self.app.reach_busy()
    }

    /// Reads the tool library again, for *Add rest rough*'s bits: none
    /// when there is no configuration or it cannot be read.
    fn read_tool_library(&mut self) {
        self.tool_library = self
            .config
            .as_ref()
            .and_then(|paths| dreamcarve_shell::library::read(paths).ok().flatten());
    }

    /// Whether a simulation is being made, or will be once the toolpaths
    /// are in: only while the Simulate step shows (phase 6, capability
    /// 108).
    #[must_use]
    pub fn simulation_busy(&self) -> bool {
        use dc_app::sim::SimState;
        self.sim_worker.busy()
            || (self.step == Step::Simulate
                && self.app.sim_blocked().is_none()
                && matches!(
                    self.app.sim_state(),
                    SimState::Empty | SimState::Stale | SimState::Building(_)
                ))
    }

    /// Where the Simulate step's playback is, and the job's length,
    /// seconds.
    #[must_use]
    pub fn sim_time_s(&self) -> (f64, f64) {
        let frame = self.sim.frame_info();
        (frame.time_s, frame.total_s)
    }

    /// Whether the Simulate step's playback is playing.
    #[must_use]
    pub fn sim_playing(&self) -> bool {
        self.sim.frame_info().playing
    }

    /// When the Simulate step's job turns the stock over, seconds into
    /// it; `None` for a job of one side.
    #[must_use]
    pub fn sim_turn_s(&self) -> Option<f64> {
        self.sim.frame_info().turn_s
    }

    /// Whether the Simulate step's playback stands on the turn.
    #[must_use]
    pub fn sim_at_turn(&self) -> bool {
        self.sim.frame_info().at_turn
    }

    /// When the Simulate step's job glues the plug of an Inlay on the
    /// model's surface in, seconds into it; `None` without one.
    #[must_use]
    pub fn sim_glue_up_s(&self) -> Option<f64> {
        self.sim.frame_info().glue_up_s
    }

    /// Whether the Simulate step's playback stands on the glue-up, where
    /// it stopped with the instruction shown.
    #[must_use]
    pub fn sim_at_glue_up(&self) -> bool {
        self.sim.frame_info().at_glue_up
    }

    /// The speed the Simulate step plays at, when it has a job.
    #[must_use]
    pub fn sim_speed(&self) -> Option<dc_app::sim::Speed> {
        self.sim.speed()
    }

    /// The Simulate step's camera, once it has shown a stock.
    #[must_use]
    pub fn sim_camera(&self) -> Option<dc_app::sim::OrbitCamera> {
        self.sim.camera()
    }

    /// The Simulate step's last picture of the stock, read back from the
    /// GPU as its bytes are (sRGB-encoded, with their alpha), for tests
    /// of what the renderer draws; `None` before one is drawn.
    #[must_use]
    pub fn sim_picture(&self) -> Option<egui::ColorImage> {
        self.sim.picture()
    }

    /// Whether the Export step is building its plan, or will once
    /// generation is over (#547): only while the step shows.
    #[must_use]
    pub fn export_planning(&self) -> bool {
        self.step == Step::Export && self.export.planning(&self.app)
    }

    /// Whether a picture is being decoded for the Add picture sheet, or
    /// a model read for the model sheet, which opens when it lands.
    #[must_use]
    pub fn opening_picture(&self) -> bool {
        self.picture_opening.is_some()
    }

    /// How many of the project's models have their picture for the 2D
    /// Viewport made, and whether one is still being made on its thread.
    #[must_use]
    pub fn model_pictures(&self) -> (usize, bool) {
        self.viewport.model_pictures()
    }

    /// The model sheet's state, while the sheet is open.
    #[must_use]
    pub fn model_sheet(&self) -> Option<&ModelImport> {
        self.model.as_ref().map(panels::model::Sheet::model)
    }

    /// Where the model sheet's preview looks from, once it has drawn the
    /// model in 3D: for tests of what the preview draws.
    #[must_use]
    pub fn model_sheet_camera(&self) -> Option<dc_app::sim::OrbitCamera> {
        self.model.as_ref().and_then(panels::model::Sheet::camera)
    }

    /// Whether a model's file is being read for its link: after a poll
    /// that found it changed, or for *Update*, *Relink…* or *Update from
    /// file…*.
    #[must_use]
    pub fn reading_sources(&self) -> bool {
        self.links.busy()
    }

    /// Whether an automatic update of a model is waiting for the Export
    /// step to be left (capability 139).
    #[must_use]
    pub fn update_waiting(&self) -> bool {
        self.links.waiting()
    }

    /// Whether a file dialog is open, its answer still to come.
    #[must_use]
    pub fn asking(&self) -> bool {
        self.asking.is_some()
    }

    /// Whether the Warnings drawer is open.
    #[must_use]
    pub fn warnings_open(&self) -> bool {
        self.warnings_open
    }

    /// The last frame's layout.
    #[must_use]
    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// The window's title as last sent.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The part of the window holding the keyboard focus after the last
    /// frame, or `None` when nothing has it.
    #[must_use]
    pub fn focus(&self) -> Option<crate::FocusRegion> {
        self.focus.region
    }

    /// Where the last frame drew the keyboard focus ring: `None` when
    /// nothing has the focus, or it came from a click (`experience.md`,
    /// section 8, "Keyboard focus").
    #[must_use]
    pub fn focus_ring(&self) -> Option<crate::FocusRing> {
        self.focus.ring
    }

    /// The status bar's message.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Whether the shell has let the window close: no unsaved changes, or
    /// the user answered the sheet.
    #[must_use]
    pub fn close_allowed(&self) -> bool {
        self.close_allowed
    }

    fn strings(&self) -> &Strings {
        self.app.strings()
    }

    /// The name the window title and the sheets use (capability 50): the
    /// file's name without its extension, or *Untitled* before the
    /// project has a file.
    pub(crate) fn display_name(&self) -> String {
        self.app.source().map_or_else(
            || self.strings().get(StrKey::AppUntitled).to_owned(),
            files::stem,
        )
    }

    /// What the steps read that the project does not hold.
    fn session(&self) -> steps::Session {
        steps::Session {
            // Saving clears the notes, and the importer's among them.
            import_warnings: self.import_warnings.min(self.app.notes().len()),
            exported: self.exported,
        }
    }

    /// The steps' states for this frame, and what a newly opened project
    /// starts with, once per project: its first step that is not complete
    /// (capability 50), and no tool in the Inspector.
    fn follow_project(&mut self, ctx: &egui::Context) {
        let now = steps::states(&self.app, &self.session());
        let replaced = self.app.replaced();
        if self.seen_project == Some(replaced) {
            let generating = self.app.generation().busy();
            self.states = steps::settle(&self.states, now, generating);
            // A project saved under another name exports beside it.
            self.export.follow(&self.app);
        } else {
            self.seen_project = Some(replaced);
            self.states = now;
            self.step = steps::opening(&now);
            panels::tools::select(ctx, None);
            // The export's choices, the last export and its setup sheet
            // are the old project's.
            self.export = panels::export::Export::new(
                &self.app,
                dreamcarve_shell::clock::today_utc(),
                self.estimate,
            );
            self.setup_sheet = None;
            self.exported = None;
        }
    }

    /// Opens `step`, with its panel showing.
    fn go_to(&mut self, step: Step) {
        self.step = step;
        self.app.prefs_mut().panels.left_open = true;
    }

    /// Disarms a pick on the Viewport whose button is no longer in view:
    /// the park point's is the Export step's, a point row's its
    /// operation's editor's.
    fn disarm_hidden_picks(&self, ctx: &egui::Context) {
        if self.step != Step::Export {
            panels::project::arm_park_pick(ctx, false);
        }
        if let Some((picking, _)) = panels::editor::point_pick(ctx)
            && (self.step != Step::Operations || self.app.editing() != Some(&picking))
        {
            panels::editor::arm_point_pick(ctx, None);
        }
    }

    /// Asks for `pending`, through the unsaved-changes sheet when the
    /// project has unsaved changes.
    fn request(&mut self, ctx: &egui::Context, pending: Pending) {
        if self.app.is_dirty() {
            self.sheet = Some(pending);
        } else {
            self.perform(ctx, pending);
        }
    }

    fn perform(&mut self, ctx: &egui::Context, pending: Pending) {
        match pending {
            Pending::Close => {
                self.close_allowed = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Pending::New => match self.app.prefs().new_project_post() {
                Ok(post) => {
                    let project = App::new_project_on(post);
                    self.app.reset(project);
                    self.import_warnings = 0;
                    self.viewport.fit_on_next_frame();
                }
                Err(e) => self.message = Some(e.to_string()),
            },
            Pending::Open => {
                let title = self.strings().get(StrKey::AppDialogOpenTitle).to_owned();
                self.ask(ctx, Ask::OpenProject { title }, Then::OpenProject);
            }
            Pending::OpenPath(path) => {
                self.open_path(&path);
            }
            Pending::Example(example) => self.open_example(example),
            Pending::NewFromDrawing => {
                let title = self
                    .strings()
                    .get(StrKey::AppDialogNewFromDrawingTitle)
                    .to_owned();
                self.ask(
                    ctx,
                    Ask::OpenDrawing { title },
                    Then::OpenDrawing(Purpose::New),
                );
            }
            Pending::NewFromPicture => {
                let title = self
                    .strings()
                    .get(StrKey::AppDialogNewFromPictureTitle)
                    .to_owned();
                self.ask(
                    ctx,
                    Ask::OpenPicture { title },
                    Then::OpenPicture(Purpose::New),
                );
            }
            Pending::NewFromModel => {
                let title = self
                    .strings()
                    .get(StrKey::AppDialogNewFromModelTitle)
                    .to_owned();
                self.ask(ctx, Ask::OpenModel { title }, Then::OpenModel(Purpose::New));
            }
            Pending::Dropped(path) => self.drop_file(&path),
        }
    }

    /// Opens the project at `path`, or says why not; whether it opened.
    fn open_path(&mut self, path: &Path) -> bool {
        let result = files::read(path).and_then(|bytes| {
            self.app
                .open(&bytes, Some(path.to_path_buf()))
                .map_err(|e| e.to_string())
        });
        match result {
            Ok(opened) => {
                self.opened(path, &opened);
                true
            }
            Err(reason) => {
                self.open_failed(path, &reason);
                false
            }
        }
    }

    /// The project at `path` is open: it is the newest recent file, the
    /// view fits it, and the status bar says so.
    fn opened(&mut self, path: &Path, opened: &dc_app::Opened) {
        self.app.prefs_mut().push_recent(path.to_path_buf());
        self.import_warnings = 0;
        self.viewport.fit_on_next_frame();
        let count = opened.notes.len().to_string();
        // The project's name, as the title has it (capability 50b:
        // *Saved plaque*).
        let name = files::stem(path);
        self.message = Some(if opened.notes.is_empty() {
            self.strings()
                .fmt(StrKey::AppMessageOpened, &[("name", &name)])
        } else {
            self.strings().fmt(
                StrKey::AppMessageOpenedNotes,
                &[("name", &name), ("count", &count)],
            )
        });
    }

    /// The file at `path` did not open: the status bar says why.
    fn open_failed(&mut self, path: &Path, reason: &str) {
        let name = files::file_name(path);
        self.message = Some(self.strings().fmt(
            StrKey::AppMessageOpenFailed,
            &[("name", &name), ("reason", reason)],
        ));
    }

    /// What a file dropped at `path` becomes (`dc_app::App::drop_file`):
    /// a `.dcv` opens, the caller having asked about unsaved changes; a
    /// drawing or a picture opens its sheet over the open project;
    /// anything else is refused in the status bar, naming the file. A
    /// picture goes by its own thread ([`Shell::open_picture`]), so a
    /// large one never holds a frame.
    fn drop_file(&mut self, path: &Path) {
        let name = files::file_name(path);
        match FileKind::of(&name) {
            // A dropped picture is a picture, as it always was: the Add
            // picture sheet, whose *Add as a model instead…* reads it as
            // heights.
            Some(FileKind::Picture(_)) => {
                self.open_picture(path, Purpose::Import);
                return;
            }
            // A mesh, or a TIFF, is a model and nothing else.
            Some(FileKind::Model(_)) => {
                self.open_model(path, Purpose::Import);
                return;
            }
            _ => {}
        }
        let bytes = match files::read(path) {
            Ok(bytes) => bytes,
            Err(reason) => {
                self.open_failed(path, &reason);
                return;
            }
        };
        match self.app.drop_file(path, bytes) {
            Ok(Dropped::Project(opened)) => {
                self.picture_opening = None;
                self.opened(path, &opened);
            }
            Ok(Dropped::Drawing(model)) => {
                self.picture = None;
                self.model = None;
                self.picture_opening = None;
                self.import = Some(panels::import::Sheet::of(path, *model));
            }
            Ok(Dropped::Picture(model)) => {
                self.import = None;
                self.model = None;
                self.picture = Some(panels::picture::Sheet::new(path, *model));
            }
            Ok(Dropped::Model(model)) => {
                self.import = None;
                self.picture = None;
                self.model = Some(panels::model::Sheet::new(path, *model));
            }
            Err(dc_app::CommandError::Load(e)) => self.open_failed(path, &e.to_string()),
            Err(e) => self.message = Some(e.to_string()),
        }
    }

    /// Opens `example` as an untitled copy: no file behind it, so Save
    /// asks where.
    fn open_example(&mut self, example: Example) {
        let result = self
            .app
            .open(example.dcv(), None)
            .map(drop)
            .map_err(|e| e.to_string());
        self.import_warnings = 0;
        self.viewport.fit_on_next_frame();
        if let Err(reason) = result {
            self.message = Some(reason);
        }
    }

    /// Runs Arrange `action` on the selection (capability 58a): one step
    /// over the unlocked shapes, the status bar naming the locked ones; a
    /// disabled group's reason, or a refusal, in the status bar instead. A
    /// turn that changes nothing (a typed 0° or 360°) is no step and says
    /// nothing.
    fn arrange(&mut self, action: dc_app::arrange::Action) {
        let selected = self.app.selection().instances().to_vec();
        // Shapes and pictures together (capability 58b).
        let pictures = self.app.selected_pictures().to_vec();
        let origin = self.app.prefs().origin;
        match dc_app::arrange::arrange_items(
            self.app.project(),
            &selected,
            &pictures,
            action,
            origin,
        ) {
            Ok(arranged) => match self.app.run(arranged.command) {
                Ok(_) => {
                    if let Some(line) =
                        dc_app::arrange::locked_message(self.app.strings(), &arranged.locked)
                    {
                        self.message = Some(line);
                    }
                }
                Err(dc_app::CommandError::NothingToDo) => {}
                Err(e) => self.message = Some(e.to_string()),
            },
            Err(why) => self.message = Some(self.strings().get(why.reason()).to_owned()),
        }
    }

    /// Does `command` of the tool strip's modify section and makes it the
    /// one its group's button holds: a tool armed (the Fillet or Chamfer
    /// tool set to the cut it names), or a command run on the selection,
    /// whose refusal the status bar says.
    fn modify(&mut self, ctx: &egui::Context, command: dc_app::tool::Modify) {
        use dc_app::tool::{Adjust, Modify};
        self.app.hold_modify(command);
        let selected = self.app.selection().instances().to_vec();
        let boolean = |app: &App, op| match dc_app::edit::boolean(
            app.project(),
            app.strings(),
            &selected,
            op,
            app.prefs().keep_tool_shapes,
        ) {
            Ok(command) => Action::run(command),
            Err(e) => Action::Refused(e.to_string()),
        };
        let follow = match command {
            Modify::Weld => boolean(&self.app, dc_app::edit::Boolean::Weld),
            Modify::Subtract => boolean(&self.app, dc_app::edit::Boolean::Subtract),
            Modify::Intersect => boolean(&self.app, dc_app::edit::Boolean::Intersect),
            Modify::Repair => {
                match dc_app::edit::repair(self.app.project(), self.app.strings(), &selected) {
                    Ok(command) => Action::run(command),
                    Err(e) => Action::Refused(e.to_string()),
                }
            }
            Modify::Chamfer | Modify::Fillet => {
                self.run(
                    ctx,
                    Action::Arm(dc_app::Tool::Adjust(Adjust::FilletCorners)),
                );
                let cut = if command == Modify::Chamfer {
                    dc_app::edit::CornerCut::Chamfer
                } else {
                    dc_app::edit::CornerCut::Fillet
                };
                Action::Tool(dc_app::tool::Event::Option(
                    dc_app::tool::ToolOption::CornerCut(cut),
                ))
            }
            Modify::Array => Action::Arm(dc_app::Tool::Adjust(Adjust::Array)),
            Modify::Mirror => Action::Arm(dc_app::Tool::Adjust(Adjust::Mirror)),
            Modify::Join => Action::Arm(dc_app::Tool::Adjust(Adjust::Join)),
            Modify::Offset => Action::Arm(dc_app::Tool::Adjust(Adjust::Offset)),
            Modify::Trim => Action::Arm(dc_app::Tool::Trim),
        };
        self.run(ctx, follow);
    }

    /// Saves to the project's file, or asks where when `as_new` or when
    /// it has none; once it is written, goes on with `next`.
    fn save(&mut self, ctx: &egui::Context, as_new: bool, next: Option<Pending>) {
        match self.app.source() {
            Some(path) if !as_new => {
                let path = path.to_path_buf();
                if self.write_project(&path)
                    && let Some(next) = next
                {
                    self.perform(ctx, next);
                }
            }
            source => {
                let file_name = source.map_or_else(
                    || format!("{}.dcv", self.app.project().name),
                    files::file_name,
                );
                let title = self.strings().get(StrKey::AppDialogSaveTitle).to_owned();
                self.ask(
                    ctx,
                    Ask::SaveProject { title, file_name },
                    Then::SaveProject(next),
                );
            }
        }
    }

    /// Saves where the save dialog answered, then goes on with `next`.
    fn save_as(&mut self, ctx: &egui::Context, asked: &Path, next: Option<Pending>) {
        // A project is a `.dcv`. A file the dialog was not asked about is
        // never replaced unseen.
        let path = files::with_extension(asked, "dcv");
        if path != asked && path.exists() {
            self.message = Some(self.strings().fmt(
                StrKey::AppMessageSaveExists,
                &[("name", &files::file_name(&path))],
            ));
            return;
        }
        if self.write_project(&path)
            && let Some(next) = next
        {
            self.perform(ctx, next);
        }
    }

    /// Writes the project to `path`, named after it; whether it was
    /// written.
    fn write_project(&mut self, path: &Path) -> bool {
        let name = files::file_name(path);
        // The project is named after its file (capability 51).
        self.app.name_after_file(&files::stem(path));
        let written = self
            .app
            .serialize()
            .map_err(|e| e.to_string())
            .and_then(|text| {
                files::write(path, text.as_bytes())
                    .map(|()| text)
                    .map_err(|e| e.to_string())
            });
        match written {
            Ok(text) => {
                self.app
                    .mark_saved(text.as_bytes(), Some(path.to_path_buf()));
                let name = files::stem(path);
                self.app.prefs_mut().push_recent(path.to_path_buf());
                self.message = Some(
                    self.strings()
                        .fmt(StrKey::AppMessageSaved, &[("name", &name)]),
                );
                true
            }
            Err(reason) => {
                self.message = Some(self.strings().fmt(
                    StrKey::AppMessageSaveFailed,
                    &[("name", &name), ("reason", &reason)],
                ));
                false
            }
        }
    }

    /// Opens the Import drawing sheet on the drawing at `path`, to import
    /// into the project or, for `Purpose::New`, to make a new project
    /// from; or says why not. The file is read here and parsed by the
    /// sheet's model.
    fn open_import(&mut self, path: &Path, purpose: Purpose) {
        let name = files::file_name(path);
        let Some(FileKind::Drawing(format)) = FileKind::of(&name) else {
            self.message = Some(
                self.strings()
                    .fmt(StrKey::AppMessageNotADrawing, &[("name", &name)]),
            );
            return;
        };
        match files::read(path) {
            Ok(bytes) => {
                // The newest file wins: a picture still being decoded is
                // let go.
                self.picture = None;
                self.model = None;
                self.picture_opening = None;
                self.import = Some(panels::import::Sheet::new(
                    path, &name, format, bytes, purpose,
                ));
            }
            Err(reason) => {
                self.message = Some(self.strings().fmt(
                    StrKey::AppMessageImportFailed,
                    &[("name", &name), ("reason", &reason)],
                ));
            }
        }
    }

    /// Opens the Add picture sheet on the picture at `path`, to add to the
    /// project or, for `Purpose::New`, to make a new project round; or
    /// says why not. The file is read here and decoded on a thread of
    /// its own; the sheet opens when the picture lands
    /// ([`Shell::poll_picture`]).
    fn open_picture(&mut self, path: &Path, purpose: Purpose) {
        let name = files::file_name(path);
        let Some(FileKind::Picture(format)) = FileKind::of(&name) else {
            self.message = Some(
                self.strings()
                    .fmt(StrKey::AppMessageNotAPicture, &[("name", &name)]),
            );
            return;
        };
        let bytes = match files::read(path) {
            Ok(bytes) => bytes,
            Err(reason) => {
                self.message = Some(self.strings().fmt(
                    StrKey::AppMessageImportFailed,
                    &[("name", &name), ("reason", &reason)],
                ));
                return;
            }
        };
        let (send, decoded) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("dreamcarve-picture".to_owned())
            .spawn(move || {
                // The window may have gone, or opened another file: then
                // nobody is listening, and that is fine.
                let _ = send.send(Landed::Picture(PictureImport::open(
                    format, &name, &bytes, purpose,
                )));
            });
        match spawned {
            Ok(_) => {
                let reading = self.strings().fmt(
                    StrKey::AppMessageReadingPicture,
                    &[("name", &files::file_name(path))],
                );
                self.message = Some(reading.clone());
                self.import = None;
                self.picture = None;
                self.model = None;
                self.picture_opening = Some(PictureOpening {
                    path: path.to_path_buf(),
                    decoded,
                    reading,
                });
            }
            Err(e) => self.message = Some(e.to_string()),
        }
    }

    /// Opens the model sheet on the file at `path`, to add to the project
    /// or, for `Purpose::New`, to make a new project round; or says why
    /// not. A mesh, a TIFF, and a PNG or a JPEG too: whoever asks for a
    /// model has said the picture is one of heights. The file is read
    /// and parsed on the import thread, with what the project will
    /// record of it; the sheet opens when it lands
    /// ([`Shell::poll_picture`]).
    fn open_model(&mut self, path: &Path, purpose: Purpose) {
        let name = files::file_name(path);
        // EPS and DXF are named, not read (capability 187).
        if let Some(refused) = dc_job::model::model_format_refused(&name) {
            self.message = Some(refused.to_string());
            return;
        }
        let Some(format) = FileKind::as_model(&name) else {
            self.message = Some(
                self.strings()
                    .fmt(StrKey::AppMessageNotAModel, &[("name", &name)]),
            );
            return;
        };
        // The project's own file, which a source beside it is recorded
        // relative to. A project not saved yet, and a new one, has none:
        // the source is then recorded where it is.
        let project_file = match purpose {
            Purpose::Import => self.app.source().map(Path::to_path_buf),
            Purpose::New => None,
        }
        .unwrap_or_default();
        let file = path.to_path_buf();
        let (send, decoded) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("dreamcarve-model".to_owned())
            .spawn(move || {
                let landed = match dreamcarve_shell::model_source::read(&project_file, &file) {
                    Ok((bytes, source)) => Landed::Model(Box::new(ModelImport::open(
                        format,
                        &name,
                        &bytes,
                        Some(source),
                        purpose,
                    ))),
                    Err(e) => Landed::Failed(e.to_string()),
                };
                // Nobody listens once another file was opened: fine.
                let _ = send.send(landed);
            });
        match spawned {
            Ok(_) => {
                let reading = self.strings().fmt(
                    StrKey::AppMessageReadingPicture,
                    &[("name", &files::file_name(path))],
                );
                self.message = Some(reading.clone());
                self.import = None;
                self.picture = None;
                self.model = None;
                self.picture_opening = Some(PictureOpening {
                    path: path.to_path_buf(),
                    decoded,
                    reading,
                });
            }
            Err(e) => self.message = Some(e.to_string()),
        }
    }

    /// What the model sheet asked for.
    fn model_request(&mut self, ctx: &egui::Context, request: panels::model::Request) {
        let Some(sheet) = self.model.take() else {
            return;
        };
        match request {
            panels::model::Request::Close => {}
            panels::model::Request::Choose => {
                let title = self.strings().get(StrKey::AppDialogModelTitle).to_owned();
                let purpose = sheet.model().purpose();
                // The sheet stays while the dialog is open, until the new
                // file lands, and if the file is no model (#731).
                self.model = Some(sheet);
                self.ask(ctx, Ask::OpenModel { title }, Then::OpenModel(purpose));
            }
            panels::model::Request::Confirm => {
                let model = sheet.model();
                let name = model.name().to_owned();
                let count = model.count().to_string();
                let result = match model.purpose() {
                    Purpose::Import => self.app.import_model(model).map(|_| {
                        // The model is on the Design step, selected.
                        self.go_to(Step::Design);
                        self.viewport.refit_if_fitted();
                        self.strings().fmt(
                            StrKey::AppMessageImportedModel,
                            &[("count", &count), ("name", &name)],
                        )
                    }),
                    Purpose::New => self.app.new_from_model(model).map(|()| {
                        self.import_warnings = 0;
                        self.viewport.fit_on_next_frame();
                        self.strings()
                            .fmt(StrKey::AppMessageNewFromModel, &[("name", &name)])
                    }),
                };
                match result {
                    Ok(message) => self.message = Some(message),
                    Err(e) => {
                        let reason = e.to_string();
                        self.message = Some(self.strings().fmt(
                            StrKey::AppMessageImportFailed,
                            &[("name", &name), ("reason", &reason)],
                        ));
                        self.model = Some(sheet);
                    }
                }
            }
        }
    }

    /// Opens the Add picture sheet once its picture is decoded; whether
    /// one is still on its way.
    fn poll_picture(&mut self) -> bool {
        let Some(opening) = self.picture_opening.take() else {
            return false;
        };
        match opening.decoded.try_recv() {
            Ok(landed) => {
                if self.message.as_deref() == Some(opening.reading.as_str()) {
                    self.message = None;
                }
                // A sheet opened meanwhile (the unsaved-changes one, the
                // library) keeps the window: the picture is dropped.
                let free = self.sheet.is_none() && self.library.is_none();
                match landed {
                    Landed::Picture(model) if free => {
                        self.import = None;
                        self.model = None;
                        self.picture = Some(panels::picture::Sheet::new(&opening.path, model));
                    }
                    Landed::Model(model) if free => {
                        self.import = None;
                        self.picture = None;
                        self.model = Some(panels::model::Sheet::new(&opening.path, *model));
                    }
                    Landed::Failed(reason) => {
                        let name = files::file_name(&opening.path);
                        self.message = Some(self.strings().fmt(
                            StrKey::AppMessageImportFailed,
                            &[("name", &name), ("reason", &reason)],
                        ));
                    }
                    Landed::Picture(_) | Landed::Model(_) => {}
                }
                false
            }
            Err(TryRecvError::Empty) => {
                self.picture_opening = Some(opening);
                true
            }
            // The thread ended without a picture, which decoding never
            // does: nothing to open.
            Err(TryRecvError::Disconnected) => false,
        }
    }

    /// What the Add picture sheet asked for.
    fn picture_request(&mut self, ctx: &egui::Context, request: panels::picture::Request) {
        let Some(sheet) = self.picture.take() else {
            return;
        };
        match request {
            panels::picture::Request::Close => {}
            // The picture is one of heights: the model sheet takes it.
            panels::picture::Request::AsModel => {
                let (path, purpose) = (sheet.path().to_path_buf(), sheet.model().purpose());
                self.open_model(&path, purpose);
            }
            panels::picture::Request::Choose => {
                let title = self.strings().get(StrKey::AppDialogPictureTitle).to_owned();
                let purpose = sheet.model().purpose();
                // The sheet stays while the dialog is open, until the new
                // picture lands, and if the file is no picture.
                self.picture = Some(sheet);
                self.ask(ctx, Ask::OpenPicture { title }, Then::OpenPicture(purpose));
            }
            panels::picture::Request::Confirm => {
                let model = sheet.model();
                let name = model.name().to_owned();
                let result = match model.purpose() {
                    Purpose::Import => self.app.import_picture(model).map(|_| {
                        // The picture is on the Design step, selected.
                        self.go_to(Step::Design);
                        self.viewport.refit_if_fitted();
                        self.strings()
                            .fmt(StrKey::AppMessageImportedPicture, &[("name", &name)])
                    }),
                    Purpose::New => self.app.new_from_picture(model).map(|()| {
                        self.import_warnings = 0;
                        self.viewport.fit_on_next_frame();
                        self.strings()
                            .fmt(StrKey::AppMessageNewFromDrawing, &[("name", &name)])
                    }),
                };
                match result {
                    Ok(message) => self.message = Some(message),
                    Err(e) => {
                        let reason = e.to_string();
                        self.message = Some(self.strings().fmt(
                            StrKey::AppMessageImportFailed,
                            &[("name", &name), ("reason", &reason)],
                        ));
                        self.picture = Some(sheet);
                    }
                }
            }
        }
    }

    /// What the Import drawing sheet asked for.
    fn import_request(&mut self, ctx: &egui::Context, request: panels::import::Request) {
        // A drag of the sheet's edge: its size, kept; the sheet stays.
        if let panels::import::Request::Resize { asked, was, screen } = request {
            panels::import::resize(self.app.prefs_mut(), asked, was, screen);
            return;
        }
        let Some(sheet) = self.import.take() else {
            return;
        };
        match request {
            panels::import::Request::Close | panels::import::Request::Resize { .. } => {}
            // The drawing is a layered map: the model sheet takes it.
            panels::import::Request::AsModel => {
                let (path, purpose) = (sheet.path().to_path_buf(), sheet.model().purpose());
                self.open_model(&path, purpose);
            }
            panels::import::Request::Choose => {
                let title = self.strings().get(StrKey::AppDialogDrawingTitle).to_owned();
                let purpose = sheet.model().purpose();
                // The sheet stays while the dialog is open; the drawing
                // chosen opens a new one in its place.
                self.import = Some(sheet);
                self.ask(ctx, Ask::OpenDrawing { title }, Then::OpenDrawing(purpose));
            }
            panels::import::Request::Confirm => {
                let model = sheet.model();
                let name = model.name().to_owned();
                // The importer's warnings become notes: the Design step
                // marks what the import left out until the file is saved.
                // A note of an artwork check that only advises (a stroke
                // with no fill) marks nothing.
                let left_out = model.left_out();
                let result = match model.purpose() {
                    Purpose::Import => self.app.import_drawing(model).map(|_| {
                        self.import_warnings += left_out;
                        let count = self.app.selection().instances().len().to_string();
                        self.strings().fmt(
                            StrKey::AppMessageImported,
                            &[("count", &count), ("name", &name)],
                        )
                    }),
                    Purpose::New => self.app.new_from_drawing(model).map(|()| {
                        self.import_warnings = left_out;
                        self.viewport.fit_on_next_frame();
                        self.strings()
                            .fmt(StrKey::AppMessageNewFromDrawing, &[("name", &name)])
                    }),
                };
                match result {
                    Ok(message) => self.message = Some(message),
                    Err(e) => {
                        let reason = e.to_string();
                        self.message = Some(self.strings().fmt(
                            StrKey::AppMessageImportFailed,
                            &[("name", &name), ("reason", &reason)],
                        ));
                        self.import = Some(sheet);
                    }
                }
            }
        }
    }

    /// What the window's close button, dropped files and the keyboard ask
    /// for, before the frame is drawn.
    fn read_input(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        // A file dialog is open (#731): the window waits for its answer,
        // as under a sheet, and takes no close, drop or key meanwhile.
        if self.asking.is_some() {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
            focus::begin(ctx, true);
            return;
        }
        // The window's close button and a dropped file open a sheet, and
        // a sheet's buttons do not run under target editing: either one
        // is Cancel first (capability 67).
        if ctx.input(|i| i.viewport().close_requested() || !i.raw.dropped_files.is_empty()) {
            self.app.cancel_targets();
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.close_allowed {
            if self.app.is_dirty() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.sheet = Some(Pending::Close);
            } else {
                self.close_allowed = true;
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        // A drop never opens a sheet above another: a project replaces the
        // Import drawing sheet or the Add picture sheet, and nothing is
        // taken while the unsaved-changes sheet or the Tool Library is
        // open.
        let other_sheet = self.sheet.is_some() || self.library.is_some();
        for path in dropped {
            if other_sheet {
                continue;
            }
            match FileKind::of(&files::file_name(&path)) {
                // A project replaces the open one: unsaved changes first.
                Some(FileKind::Project) => {
                    self.import = None;
                    self.picture = None;
                    self.model = None;
                    self.request(ctx, Pending::Dropped(path));
                }
                _ => self.drop_file(&path),
            }
        }
        let sheet_open = self.sheet.is_some()
            || self.library.is_some()
            || self.import.is_some()
            || self.picture.is_some()
            || self.model.is_some()
            || self.export.result_sheet().is_some();
        focus::begin(ctx, sheet_open);
        if self.app.target_editing().is_some() {
            // Target editing has two keys, Enter for Done and Escape for
            // Cancel; no other shortcut runs under it (capability 67).
            if !sheet_open {
                let (done, cancel) = ctx.input_mut(|input| {
                    (
                        input.consume_key(Modifiers::NONE, Key::Enter),
                        input.consume_key(Modifiers::NONE, Key::Escape),
                    )
                });
                if cancel {
                    actions.push(Action::CancelTargets);
                } else if done {
                    actions.push(Action::CommitTargets);
                }
            }
        } else if !sheet_open {
            let keyed = shortcuts(ctx, &self.app);
            if !keyed.is_empty() {
                // A command's key leaves the field being typed in, which
                // writes its text first (capability 52): Save saves it,
                // and a step's key does not lose it with the panel.
                crate::widgets::unit_field::flush(ctx);
            }
            actions.extend(keyed);
            // The drawing's keys are the 2D Viewport's: on the Simulate
            // step they would change shapes that are not in view, and
            // the step has its own (phase 6, capability 126).
            if self.step == Step::Simulate {
                actions.extend(sim::keys(ctx, &self.app));
            } else {
                actions.extend(viewport::keys(ctx, &self.app));
            }
        }
    }

    /// The selected shapes' names, a line each: what Cut and Copy leave
    /// on the system's clipboard. The shapes themselves are on the app's
    /// (`dc_app::clipboard`); the text is there so that the system sends
    /// the Paste key on, which it does only when its clipboard holds
    /// something.
    fn clipboard_text(&self) -> String {
        let selected = self.app.selection().instances();
        self.app
            .project()
            .instances
            .iter()
            .filter(|instance| selected.contains(&instance.id))
            .map(|instance| instance.name.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// After a copy: the names to the system's clipboard, and the status
    /// bar says what was copied, since nothing on the drawing does.
    fn clipboard_filled(&mut self, ctx: &egui::Context) {
        ctx.copy_text(self.clipboard_text());
        let app = &self.app;
        let strings = app.strings();
        let subject = match app.selection().instances() {
            [id] => {
                let name = app
                    .project()
                    .instances
                    .iter()
                    .find(|instance| instance.id == *id)
                    .map_or(id.as_str(), |instance| instance.name.as_str());
                strings.fmt(StrKey::CommandSubjectOne, &[("name", name)])
            }
            ids => strings.fmt(
                StrKey::CommandSubjectMany,
                &[("count", &ids.len().to_string())],
            ),
        };
        self.message = Some(strings.fmt(StrKey::AppMessageCopied, &[("subject", &subject)]));
    }

    /// *Add font…*: the file the user picks is read, checked to be a
    /// font, copied to the user's fonts folder, and chosen: for the Text
    /// tool while it is armed, else for the one text selected. A file
    /// that is no font is refused with the reason, and not copied.
    fn add_font(&mut self, ctx: &egui::Context) {
        let title = self.strings().get(StrKey::AppDialogFontTitle).to_owned();
        self.ask(ctx, Ask::OpenFont { title }, Then::AddFont);
    }

    /// *Add font…*, answered with the file at `path`.
    fn add_font_from(&mut self, path: &Path) {
        let name = files::file_name(path);
        let failed = |strings: &Strings, reason: String| {
            strings.fmt(
                StrKey::AppMessageFontFailed,
                &[("name", &name), ("reason", &reason)],
            )
        };
        let bytes = match dreamcarve_shell::fonts::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.message = Some(failed(self.strings(), e.to_string()));
                return;
            }
        };
        let font = match self.app.add_font(std::sync::Arc::from(bytes.as_slice())) {
            Ok(font) => font,
            Err(e) => {
                self.message = Some(failed(self.strings(), e.to_string()));
                return;
            }
        };
        // Kept for the next run; without a config directory the font is
        // on hand until the app is closed.
        if let Some(paths) = &self.config
            && let Err(e) = dreamcarve_shell::fonts::add(paths, &name, &bytes)
        {
            self.message = Some(failed(self.strings(), e.to_string()));
            return;
        }
        let label = dc_app::fonts::label(&font.family, &font.style);
        self.message = Some(
            self.strings()
                .fmt(StrKey::AppMessageFontAdded, &[("name", &label)]),
        );
        if self.app.tool() == dc_app::Tool::Draw(dc_app::Drawing::Text) {
            self.app
                .tool_event(dc_app::tool::Event::Option(dc_app::tool::ToolOption::Font(
                    font,
                )));
        } else {
            self.edit_text(&dc_app::text::TextEdit::Font(font));
        }
    }

    /// A change to the one selected text's sizes, as one undo step;
    /// what changes nothing says nothing.
    fn edit_text(&mut self, edit: &dc_app::text::TextEdit) {
        let [id] = self.app.selection().instances() else {
            return;
        };
        let command = dc_app::text::set(
            self.app.project(),
            self.app.strings(),
            self.app.fonts(),
            id,
            edit,
        );
        match command.and_then(|command| self.app.run(command)) {
            Ok(_) | Err(dc_app::CommandError::NothingToDo) => {}
            Err(e) => self.message = Some(e.to_string()),
        }
    }

    /// Arms Select when another tool has the pointer: what it was
    /// working on has just been cut, or is no longer what is selected.
    fn put_down_tool(&mut self, ctx: &egui::Context) {
        if self.app.tool() != dc_app::Tool::Select {
            self.app.arm(dc_app::Tool::Select);
        }
        self.viewport.reset_clicks();
        ctx.request_repaint();
    }

    fn run(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::New => self.request(ctx, Pending::New),
            Action::Open => self.request(ctx, Pending::Open),
            Action::OpenRecent(path) => self.request(ctx, Pending::OpenPath(path)),
            Action::OpenExample(example) => self.request(ctx, Pending::Example(example)),
            Action::Save => self.save(ctx, false, None),
            Action::SaveAs => self.save(ctx, true, None),
            Action::ImportDrawing => {
                let title = self.strings().get(StrKey::AppDialogDrawingTitle).to_owned();
                self.ask(
                    ctx,
                    Ask::OpenDrawing { title },
                    Then::OpenDrawing(Purpose::Import),
                );
            }
            Action::NewFromDrawing => self.request(ctx, Pending::NewFromDrawing),
            Action::ImportSheet(request) => self.import_request(ctx, request),
            Action::ImportPicture => {
                let title = self.strings().get(StrKey::AppDialogPictureTitle).to_owned();
                self.ask(
                    ctx,
                    Ask::OpenPicture { title },
                    Then::OpenPicture(Purpose::Import),
                );
            }
            Action::NewFromPicture => self.request(ctx, Pending::NewFromPicture),
            Action::PictureSheet(request) => self.picture_request(ctx, request),
            Action::ImportModel => {
                let title = self.strings().get(StrKey::AppDialogModelTitle).to_owned();
                self.ask(
                    ctx,
                    Ask::OpenModel { title },
                    Then::OpenModel(Purpose::Import),
                );
            }
            Action::NewFromModel => self.request(ctx, Pending::NewFromModel),
            Action::ModelSheet(request) => self.model_request(ctx, request),
            Action::Undo => {
                self.app.undo();
            }
            Action::Redo => {
                self.app.redo();
            }
            Action::Quit => self.request(ctx, Pending::Close),
            Action::FitStock { margin_mm } => {
                if let Err(e) = self.app.run(Command::FitStockToShapes { margin_mm }) {
                    self.message = Some(e.to_string());
                }
            }
            Action::SetTheme(theme) => self.app.prefs_mut().theme = theme,
            Action::GoTo(step) => self.go_to(step),
            Action::Continue => self.go_to(steps::next(&self.states, self.step)),
            Action::ToggleStepPanel => {
                let panels = &mut self.app.prefs_mut().panels;
                panels.left_open = !panels.left_open;
                self.prefs_touched = true;
            }
            Action::CloseInspector => match self.step {
                Step::Design => self.app.select(dc_app::Selection::Nothing),
                Step::Tools => panels::tools::select(ctx, None),
                Step::Operations => self.app.edit(None),
                Step::Stock | Step::Simulate | Step::Export => {}
            },
            Action::PruneRecent => {
                files::recent(self.app.prefs_mut());
            }
            Action::OpenBook(page) => ctx.open_url(egui::OpenUrl::new_tab(page.url())),
            Action::About => {
                self.message = Some(self.strings().fmt(
                    StrKey::AppMessageAbout,
                    &[("version", env!("CARGO_PKG_VERSION"))],
                ));
            }
            Action::Answer(answer) => self.answer(ctx, answer),
            // A model's *Relink…* and *Update from file…* ask for the file
            // as every dialog does (#731); the links read what is chosen.
            Action::Links(super::links::Request::Relink(id)) => {
                let title = self.strings().get(StrKey::AppDialogRelinkTitle).to_owned();
                self.ask(ctx, Ask::OpenModel { title }, Then::Relink(id));
            }
            Action::Links(super::links::Request::UpdateFrom(id)) => {
                let title = self
                    .strings()
                    .get(StrKey::AppDialogUpdateFromTitle)
                    .to_owned();
                self.ask(ctx, Ask::OpenModel { title }, Then::UpdateFrom(id));
            }
            Action::Links(request) => {
                let now_s = ctx.input(|i| i.time);
                let said = self.links.request(&mut self.app, request, now_s);
                if said.is_some() {
                    self.message = said;
                }
                ctx.request_repaint();
            }
            Action::Run(command) => {
                // A scale of a model follows its size lock.
                let command = panels::model_properties::sized(ctx, &self.app, *command);
                if let Err(e) = self.app.run(command) {
                    self.message = Some(e.to_string());
                }
            }
            Action::Arrange(action) => self.arrange(action),
            Action::OpenRotate => {
                // The popover hangs from the Arrange group, which is the
                // Design step's.
                self.go_to(Step::Design);
                panels::arrange::open_rotate(ctx);
            }
            Action::Rename(id) => {
                // The name is edited in its Design Tree row, so the tree
                // shows.
                self.go_to(Step::Design);
                panels::tree::start_rename(ctx, self.app.project(), &id);
            }
            Action::RenamePicture(id) => {
                self.go_to(Step::Design);
                panels::tree::start_rename_picture(ctx, self.app.project(), &id);
            }
            Action::RenameGroup(id) => {
                self.go_to(Step::Design);
                panels::tree::start_rename_group(ctx, self.app.project(), &id);
            }
            Action::ShowProject => self.go_to(Step::Stock),
            Action::SetSection { name, open } => {
                self.app.prefs_mut().sections.insert(name, open);
                self.prefs_touched = true;
            }
            Action::RevealSection(name) => {
                self.app.prefs_mut().sections.insert(name, true);
            }
            Action::Refused(reason) => self.message = Some(reason),
            // A tool that changes an outline is not for a model
            // (capability 154): the reason, and the tool in hand stays.
            Action::Arm(tool) if self.app.arm_refusal(tool).is_some() => {
                self.message = self.app.arm_refusal(tool);
            }
            Action::Arm(tool) => {
                self.app.arm(tool);
                if self.app.tool() != dc_app::Tool::Select {
                    // A tool works on the drawing, which is the Design
                    // step's; a pick armed elsewhere would take its click.
                    panels::project::arm_park_pick(ctx, false);
                    panels::editor::arm_point_pick(ctx, None);
                    self.go_to(Step::Design);
                }
                self.viewport.reset_clicks();
                ctx.request_repaint();
            }
            Action::Tool(event) => {
                let reply = self.app.tool_event(event);
                if let Some(reason) = reply.refused {
                    self.message = Some(reason);
                }
                ctx.request_repaint();
            }
            Action::SetSnap(snap) => self.app.prefs_mut().snap = snap.normalized(),
            Action::SetAlignToStock(on) => self.app.prefs_mut().adjust.align_to_stock = on,
            Action::SetKeepToolShapes(on) => self.app.prefs_mut().keep_tool_shapes = on,
            Action::SetLinkedCopies(on) => {
                self.app.prefs_mut().copy_link = dc_app::CopyLink::from_linked(on);
            }
            Action::SetDrawingConstruction(on) => self.app.set_drawing_construction(on),
            Action::Modify(command) => self.modify(ctx, command),
            Action::SetOrigin(origin) => self.app.prefs_mut().origin = origin,
            Action::AddFont => self.add_font(ctx),
            Action::EditText(edit) => self.edit_text(&edit),
            Action::Copy => {
                if self.app.copy_selection() > 0 {
                    self.clipboard_filled(ctx);
                }
            }
            Action::Cut => {
                // The names are read before the shapes go.
                let held = self.clipboard_text();
                match self.app.cut_selection() {
                    Ok(_) => {
                        ctx.copy_text(held);
                        self.put_down_tool(ctx);
                    }
                    Err(e) => self.message = Some(e.to_string()),
                }
            }
            Action::Paste(at) => {
                let at_mm = match at {
                    PasteAt::Pointer => self.viewport.cursor_mm(),
                    PasteAt::Point(at) => Some(at),
                    PasteAt::Offset => None,
                };
                match self.app.paste(at_mm) {
                    Ok(_) => {
                        // What was pasted is on the drawing, selected.
                        self.put_down_tool(ctx);
                        self.go_to(Step::Design);
                    }
                    Err(e) => self.message = Some(e.to_string()),
                }
            }
            Action::SetGridSpacing(spacing) => self.app.prefs_mut().grid_spacing_mm = spacing,
            Action::UseForNewProjects => {
                let post = self.app.project().post_processor.clone();
                self.app.prefs_mut().machine = Some(post);
            }
            Action::OpenLibrary => {
                self.library = Some(panels::library::Sheet::open(
                    self.config.as_ref(),
                    self.app.strings(),
                ));
            }
            Action::OpenLibraryFor { op, key } => {
                self.library = Some(
                    panels::library::Sheet::open(self.config.as_ref(), self.app.strings())
                        .choosing_for(op, key),
                );
            }
            Action::Library(panels::library::Request::Close) => {
                self.library = None;
                self.read_tool_library();
            }
            // The library's file dialogs are the shell's: it asks, and
            // hands the sheet the answer.
            Action::Library(panels::library::Request::Import) => {
                if self.config.is_some() && self.library.is_some() {
                    let title = self
                        .strings()
                        .get(StrKey::AppDialogLibraryImportTitle)
                        .to_owned();
                    self.ask(ctx, Ask::OpenLibrary { title }, Then::ImportLibrary);
                }
            }
            Action::Library(panels::library::Request::Export) => {
                if self
                    .library
                    .as_ref()
                    .is_some_and(panels::library::Sheet::readable)
                {
                    let ask = Ask::SaveLibrary {
                        title: self
                            .strings()
                            .get(StrKey::AppDialogLibraryExportTitle)
                            .to_owned(),
                        file_name: dreamcarve_shell::config_dir::LIBRARY_FILE_NAME.to_owned(),
                    };
                    self.ask(ctx, ask, Then::ExportLibrary);
                }
            }
            Action::Library(request) => self.library_request(request),
            Action::SaveToLibrary(id) => {
                self.message = panels::library::save_to_library(
                    &self.app,
                    self.config.as_ref(),
                    &id,
                    self.library.as_mut(),
                )
                .or(self.message.take());
            }
            Action::SetCamera(camera) => {
                // The frame's camera, as the Viewport left it. When the
                // side shown changed in the same frame (the side switch,
                // an undo of Sides), the app has since turned its camera
                // about the table's point at the pane's centre: that
                // stands, and the frame's camera gives only the pane's
                // size.
                let now = self.app.view().camera;
                self.app.view_mut().camera = if camera.turned == now.turned {
                    camera
                } else {
                    dc_app::Camera {
                        viewport_px: camera.viewport_px,
                        ..now
                    }
                };
            }
            Action::SetVisibility(visibility) => self.app.set_visibility(visibility),
            Action::SetColour(colour) => self.app.set_colour(colour),
            Action::OpenToolpaths => {
                egui::Popup::open_id(ctx, crate::shell::toolpaths::popover_id());
            }
            Action::ShowAllToolpaths => self.app.view_mut().show_all(),
            Action::HideAllToolpaths => {
                let scene = self.app.scene().clone();
                self.app.view_mut().hide_all(&scene);
            }
            Action::Select(selection) => self.app.select(selection),
            Action::FitView if self.step == Step::Simulate => self.sim.act(SimAct::Fit),
            Action::FitView => {
                let app = &self.app;
                let bounds = dc_app::viewport::camera::fit_bounds(app.project(), app.scene());
                // Clear of the Viewport's floating controls.
                let ways = self.viewport.fit_ways();
                self.app.view_mut().camera.fit_clear(bounds, &ways);
                self.viewport.mark_fitted(true);
                ctx.request_repaint();
            }
            Action::ZoomToSelection => {
                let selected = self.app.selection().instances();
                let pictures = self.app.selected_pictures();
                // Shapes and pictures together frame their joint box.
                let shapes = self.app.scene().bounds_of(selected);
                let bounds = match (
                    shapes,
                    dc_app::pictures::bounds(self.app.project(), pictures),
                ) {
                    (Some(a), Some(b)) => Some(a.including(b.min).including(b.max)),
                    (one, other) => one.or(other),
                };
                if let Some(bounds) = bounds {
                    let ways = self.viewport.fit_ways();
                    self.app.view_mut().camera.fit_clear(bounds, &ways);
                    self.viewport.mark_fitted(false);
                    ctx.request_repaint();
                }
            }
            Action::ClearSelection => {
                self.app.select(dc_app::Selection::Nothing);
                self.viewport.reset_clicks();
                ctx.request_repaint();
            }
            Action::OpenRow {
                selection,
                op,
                field,
                at_mm,
            } => {
                // The user is at a row of their own choosing now.
                self.finding = None;
                // A row at a point frames it: where an outline crosses
                // itself is seen, not read as coordinates.
                if let Some(at) = at_mm {
                    self.viewport.frame_point(at);
                }
                let owner = selection.as_ref().and_then(steps::owner);
                if let Some(selection) = selection {
                    self.app.select(selection);
                }
                match (owner, op, field) {
                    // An operation's field: the editor, at that field.
                    (_, Some(op), Some(field)) => {
                        self.app.edit(Some(op.clone()));
                        panels::editor::request_focus(ctx, op, field);
                        self.go_to(Step::Operations);
                    }
                    (Some(step), _, _) => self.go_to(step),
                    // A field of no operation and no shape: the step that
                    // edits it, with the field focused; a tool's is shown
                    // in the Inspector.
                    (None, _, Some(field)) => {
                        let step = steps::step_of_field(&field);
                        match step {
                            Step::Tools => {
                                panels::tools::open_field(ctx, self.app.project(), &field);
                            }
                            Step::Stock | Step::Export => {
                                panels::project::request_focus(ctx, &field);
                            }
                            Step::Design | Step::Operations | Step::Simulate => {}
                        }
                        // A setting's section opens, so the field is in
                        // view.
                        if let Some(name) = panels::project::group_section(&field) {
                            self.app.prefs_mut().sections.insert(name.to_owned(), true);
                        }
                        self.go_to(step);
                    }
                    (None, _, None) => {}
                }
            }
            Action::ToggleWarnings => {
                self.warnings_open = !self.warnings_open;
                self.finding = None;
            }
            Action::OpenWarnings => self.warnings_open = true,
            // A key or a menu row of the Simulate step asks nothing of
            // another step.
            Action::Sim(_) if self.step != Step::Simulate => {}
            Action::Sim(act) => {
                self.sim.act(act);
                // The speed chosen is a preference (capability 124).
                if matches!(act, SimAct::Speed(_) | SimAct::Faster | SimAct::Slower)
                    && let Some(speed) = self.sim.speed()
                    && self.app.prefs().sim.speed != Some(speed)
                {
                    self.app.prefs_mut().sim.speed = Some(speed);
                    self.prefs_touched = true;
                }
            }
            Action::SetSimPrefs(prefs) => {
                if self.app.prefs().sim != prefs {
                    self.app.prefs_mut().sim = prefs;
                    self.prefs_touched = true;
                }
            }
            Action::SetSimBoard(board) => self.app.set_sim_board(board),
            Action::StopSimulation => self.app.stop_sim(),
            Action::SimulateAgain => self.app.simulate_again(),
            Action::ShowFinding(row) => {
                self.warnings_open = true;
                self.finding = Some(row);
                self.finding_scroll = true;
            }
            Action::ShowNote(op) => {
                self.warnings_open = true;
                self.note_target = Some(op);
            }
            // The OS clipboard needs eframe's `clipboard` feature, off
            // until `deny.toml` admits its BSL-1.0 Windows crates (#532);
            // egui keeps the text until then.
            Action::CopyWarnings => ctx.copy_text(dc_app::warnings::copy_text(&self.app)),
            Action::StopGeneration => self.app.stop(),
            Action::RegenerateAll => self.app.regenerate_all(),
            Action::OpenUrl(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
            Action::EditOperation(id) => {
                self.app.edit(Some(id));
                self.go_to(Step::Operations);
            }
            Action::ShowSide(face) => {
                self.app.set_face(face);
                // On the Simulate step a press of the switch is a seek:
                // the stock as that side leaves it.
                if self.step == Step::Simulate {
                    self.sim.act(SimAct::ShowSide(face));
                    // And the 3D view goes under the stock for the
                    // bottom, and back for the top (2026-12-07).
                    if let Some(flip) = self.app.project().stock.sides.flip() {
                        self.sim.turn_view(face, flip, true);
                    }
                }
            }
            Action::FollowSide(face) => self.app.set_face(face),
            Action::AddOperation {
                kind,
                targets,
                pictures,
            } => {
                let app = &self.app;
                // A new operation is on the side being looked at
                // (two-sided functional spec, capability 160).
                let added = dc_app::operations::add_on(
                    app.project(),
                    app.strings(),
                    kind,
                    &targets,
                    &pictures,
                    app.face(),
                );
                match added {
                    Some(command) => {
                        if let Err(e) = self.app.run(command) {
                            self.message = Some(e.to_string());
                        }
                        self.go_to(Step::Operations);
                    }
                    None => {
                        self.message = Some(
                            self.strings()
                                .get(StrKey::OperationsAddSelectShapes)
                                .to_owned(),
                        );
                    }
                }
            }
            Action::AddOnBothSides { kind, targets } => {
                let app = &self.app;
                let added = dc_app::twins::add_on_both_sides(
                    app.project(),
                    app.strings(),
                    kind,
                    &targets,
                    app.face(),
                );
                if let Some(command) = added
                    && let Err(e) = self.app.run(command)
                {
                    self.message = Some(e.to_string());
                }
                self.go_to(Step::Operations);
            }
            Action::DismissAddTwins => self.app.dismiss_add_twins(),
            Action::ToggleOperationHidden(id) => self.app.toggle_hidden(&id),
            Action::EditForShape(op) => {
                if let Some(op) = &op {
                    panels::operations::reveal(ctx, op.clone());
                }
                self.app.edit(op);
            }
            Action::ShowOperation(op) => {
                self.app.edit(Some(op.clone()));
                panels::operations::reveal(ctx, op);
                self.go_to(Step::Operations);
            }
            Action::EditTargets(op) => {
                // The mode is on the drawing: no tool and no pick stays
                // armed under it.
                self.app.arm(dc_app::Tool::Select);
                panels::project::arm_park_pick(ctx, false);
                panels::editor::arm_point_pick(ctx, None);
                self.app.edit_targets(&op);
                self.viewport.reset_clicks();
                ctx.request_repaint();
            }
            Action::ToggleTarget(id) => self.app.toggle_target(&id),
            Action::BoxTargets { ids, remove } => self.app.box_targets(&ids, remove),
            Action::CommitTargets => {
                if let Err(e) = self.app.commit_targets() {
                    self.message = Some(e.to_string());
                }
                ctx.request_repaint();
            }
            Action::CancelTargets => {
                self.app.cancel_targets();
                ctx.request_repaint();
            }
            Action::Export(request) => self.export_request(ctx, request),
            Action::SaveSetupSheet => self.save_setup_sheet(ctx),
            Action::PlaceModelTabs(instance) => {
                self.app.place_model_tabs(&instance);
                panels::project::arm_park_pick(ctx, false);
                panels::editor::arm_point_pick(ctx, None);
                self.go_to(Step::Design);
                self.viewport.reset_clicks();
                ctx.request_repaint();
            }
            Action::PlaceTabs(op) => {
                let notes = self.app.notes().len();
                match self.app.place_tabs(&op) {
                    // What placing found is in the drawer: open it.
                    Ok(_) if self.app.notes().len() > notes => self.warnings_open = true,
                    Ok(_) => {}
                    Err(e) => self.message = Some(e.to_string()),
                }
            }
        }
    }

    /// Writes the last export's setup sheet where the user picks, beside
    /// the programs by default, through the staged write (capability
    /// 77b). Writing it is not an export: no program, no project change.
    fn save_setup_sheet(&mut self, ctx: &egui::Context) {
        let Some(setup) = &self.setup_sheet else {
            return;
        };
        let ask = Ask::SaveSetupSheet {
            title: self.strings().get(StrKey::ExportSetupSheetTitle).to_owned(),
            dir: setup.dir.clone(),
            file_name: setup.file_name.clone(),
        };
        self.ask(ctx, ask, Then::SaveSetupSheet);
    }

    /// Writes the last export's setup sheet where the save dialog
    /// answered.
    fn write_setup_sheet(&mut self, asked: &Path) {
        let Some(setup) = self.setup_sheet.clone() else {
            return;
        };
        let strings = self.strings().clone();
        // A setup sheet is an `.html` page, which a double-click opens in
        // a browser; a file the dialog was not asked about is never
        // replaced unseen.
        let path = files::with_extension(asked, "html");
        if path != asked && path.exists() {
            self.message = Some(strings.fmt(
                StrKey::ExportSetupSheetExists,
                &[("name", &files::file_name(&path))],
            ));
            return;
        }
        let written = StagedFile::write(&path, setup.html.as_bytes())
            .and_then(|staged| commit_all(vec![staged]));
        self.message = Some(match written {
            Ok(()) => strings.fmt(
                StrKey::ExportSetupSheetSaved,
                &[("path", &path.display().to_string())],
            ),
            Err(e) => strings.fmt(
                StrKey::ExportSetupSheetFailed,
                &[("reason", &e.to_string())],
            ),
        });
    }

    /// What the Tool Library sheet asked for, but its file dialogs.
    fn library_request(&mut self, request: panels::library::Request) {
        let adding = matches!(request, panels::library::Request::Add);
        let Some(sheet) = self.library.as_mut() else {
            return;
        };
        if let Some(message) =
            panels::library::perform(sheet, request, &mut self.app, self.config.as_ref())
        {
            self.message = Some(message);
        }
        // *Add to project* is the sheet's primary action and its last:
        // with the tools in the project the sheet closes, and the status
        // bar says what was added. Left open, its scrim took the next
        // click, wherever it was aimed. A refusal keeps the sheet, which
        // shows the reason.
        if adding && sheet.succeeded() {
            self.library = None;
            self.read_tool_library();
        }
    }

    /// Shows file dialog `ask`, `then` saying what its answer is for. A
    /// dialog that answers later is polled each frame
    /// ([`Shell::poll_dialog`]); one at a time, so while one is open
    /// another is not shown.
    fn ask(&mut self, ctx: &egui::Context, ask: Ask, then: Then) {
        if self.asking.is_some() {
            return;
        }
        match self.dialogs.ask(ask) {
            Reply::Now(answer) => self.answered(ctx, then, answer),
            Reply::Later(answer) => {
                self.asking = Some(Asking { then, answer });
                ctx.request_repaint();
            }
            Reply::Failed(reason) => self.message = Some(reason),
        }
    }

    /// Finishes what the open file dialog asked for once its answer has
    /// landed; whether a dialog is still open.
    fn poll_dialog(&mut self, ctx: &egui::Context) -> bool {
        let Some(asking) = self.asking.take() else {
            return false;
        };
        match asking.answer.try_recv() {
            Ok(answer) => self.answered(ctx, asking.then, answer),
            Err(TryRecvError::Empty) => self.asking = Some(asking),
            // The dialog's thread ended with no answer: a cancel.
            Err(TryRecvError::Disconnected) => self.answered(ctx, asking.then, None),
        }
        // The answer may have asked again (Save, then Open).
        self.asking.is_some()
    }

    /// The rest of the command that showed a file dialog, with its
    /// answer. A cancelled dialog does nothing more.
    fn answered(&mut self, ctx: &egui::Context, then: Then, answer: Option<PathBuf>) {
        let Some(path) = answer else {
            return;
        };
        match then {
            Then::OpenProject => {
                self.open_path(&path);
            }
            Then::SaveProject(next) => self.save_as(ctx, &path, next),
            Then::OpenDrawing(purpose) => self.open_import(&path, purpose),
            Then::OpenPicture(purpose) => {
                // An Add picture sheet that chose again stays until the
                // new picture lands, and if the file is no picture.
                let sheet = self.picture.take();
                self.open_picture(&path, purpose);
                if sheet.is_some() {
                    self.picture = sheet;
                }
            }
            Then::AddFont => self.add_font_from(&path),
            Then::ImportLibrary => self.library_request(panels::library::Request::ImportFile(path)),
            Then::ExportLibrary => self.library_request(panels::library::Request::ExportFile(path)),
            Then::ExportFolder { export } => {
                self.export.set_dir(path);
                if export {
                    self.export_now();
                }
            }
            Then::SaveSetupSheet => self.write_setup_sheet(&path),
            Then::OpenModel(purpose) => {
                // A model sheet that chose again stays until the new file
                // lands, and if the file is no model.
                let sheet = self.model.take();
                self.open_model(&path, purpose);
                if sheet.is_some() {
                    self.model = sheet;
                }
            }
            Then::Relink(id) => {
                self.links
                    .named(&self.app, &path, super::links::Named::Relink(id));
                ctx.request_repaint();
            }
            Then::UpdateFrom(id) => {
                self.links
                    .named(&self.app, &path, super::links::Named::UpdateFrom(id));
                ctx.request_repaint();
            }
        }
    }

    /// Asks for the folder to export to with the native dialog, starting
    /// in the one chosen; with `export`, the export runs once it is
    /// chosen.
    fn choose_export_folder(&mut self, ctx: &egui::Context, export: bool) {
        let title = self.strings().get(StrKey::ExportChooseTitle).to_owned();
        let start = self.export.dir().map(Path::to_path_buf);
        self.ask(
            ctx,
            Ask::ExportFolder { title, start },
            Then::ExportFolder { export },
        );
    }

    /// Writes the programs to the folder chosen, unless the step refuses.
    fn export_now(&mut self) {
        // The command of the header's button, which the step's refusal
        // disables: nothing runs past it another way.
        if self.export.refusal(&self.app).is_some() {
            return;
        }
        if let Some(message) = panels::export::export(&mut self.export, &mut self.app) {
            self.message = Some(message);
            self.setup_sheet = self.export.setup_sheet().cloned();
            self.exported = Some(self.app.snapshot());
        }
    }

    /// What the Export step asked for.
    fn export_request(&mut self, ctx: &egui::Context, request: panels::export::Request) {
        use panels::export::Request;
        match request {
            Request::Done => self.export.show_result(false),
            Request::ShowResult => self.export.show_result(true),
            Request::ChooseFolder => self.choose_export_folder(ctx, false),
            Request::SetStem(stem) => self.export.set_stem(stem),
            Request::SetBoards(boards) => self.export.set_boards(boards),
            Request::ToggleInstructions => self.export.toggle_instructions(),
            Request::Export => {
                if self.export.refusal(&self.app).is_some() {
                    return;
                }
                // A project never saved has no folder yet: ask first, and
                // write nothing when the dialog is cancelled.
                if self.export.dir().is_none() {
                    self.choose_export_folder(ctx, true);
                } else {
                    self.export_now();
                }
            }
            Request::Copied => {
                let folder = self
                    .setup_sheet
                    .as_ref()
                    .map(|s| s.dir.display().to_string());
                if let Some(path) = folder {
                    let message = self
                        .strings()
                        .fmt(StrKey::ExportResultCopied, &[("path", &path)]);
                    self.message = Some(message);
                }
            }
            Request::ShowInFolder => panels::export::show_in_folder(&self.export),
            // The drawer at the first error: open, and what that row
            // names selected, as clicking the row would.
            Request::ShowErrors => {
                self.warnings_open = true;
                let first = dc_app::warnings::panel(&self.app)
                    .into_iter()
                    .flat_map(|g| g.rows)
                    .find(|r| r.level == dc_app::warnings::Level::Error);
                if let Some(selection) = first.and_then(|r| r.selection()) {
                    if let Some(step) = steps::owner(&selection) {
                        self.go_to(step);
                    }
                    self.app.select(selection);
                }
            }
        }
    }

    fn answer(&mut self, ctx: &egui::Context, answer: Answer) {
        let Some(pending) = self.sheet.take() else {
            return;
        };
        match answer {
            Answer::Cancel => {}
            Answer::DontSave => self.perform(ctx, pending),
            Answer::Save => self.save(ctx, false, Some(pending)),
        }
    }

    /// Sends the title when it changed: the project's name and `*` when
    /// unsaved (capabilities 50 and 51), as the header shows it.
    fn update_title(&mut self, ctx: &egui::Context) {
        let key = if self.app.is_dirty() {
            StrKey::AppTitleUnsaved
        } else {
            StrKey::AppTitle
        };
        let title = self.strings().fmt(key, &[("name", &self.display_name())]);
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    /// Remembers the window's place for the next session.
    fn record_window(&mut self, ctx: &egui::Context) {
        let (outer, maximized) = ctx.input(|i| {
            (
                i.viewport().outer_rect,
                i.viewport().maximized.unwrap_or(false),
            )
        });
        let inner = ctx.input(|i| i.viewport().inner_rect);
        if let (Some(outer), Some(inner)) = (outer, inner) {
            self.app.prefs_mut().window = Some(dc_app::WindowGeometry {
                x: f64::from(outer.min.x),
                y: f64::from(outer.min.y),
                width: f64::from(inner.width()),
                height: f64::from(inner.height()),
                maximized,
            });
        }
    }

    /// Writes `gui.toml` when a preference changed. The window's place is
    /// written on exit only, since it changes with every move.
    ///
    /// While the file on disk is one that could not be read
    /// ([`Shell::prefs_held`]) nothing is written until the user changes
    /// a preference: the recent files, the window's place and the
    /// sections and panels the app opens by itself are bookkeeping, and
    /// must not replace a file the user may yet mend. Once they do change
    /// one, the file is theirs to overwrite, and the drawer's hint goes.
    fn persist(&mut self, on_exit: bool) {
        let mut file = files::prefs_to_file(self.app.prefs());
        if !on_exit {
            file.window = self.written.window;
        }
        if file == self.written {
            return;
        }
        if self.prefs_held {
            if !(self.prefs_touched || user_set(&file) != user_set(&self.written)) {
                return;
            }
            self.prefs_held = false;
            self.app.set_hints(Vec::new());
        }
        if let Some(paths) = &self.config
            && let Err(e) = gui_prefs::save(paths, &file)
        {
            let reason = e.to_string();
            self.message = Some(
                self.strings()
                    .fmt(StrKey::AppMessagePrefsFailed, &[("reason", &reason)]),
            );
        }
        self.written = file;
    }
}

/// The part of `gui.toml`'s record only the user's own choices change:
/// the appearance, what the Viewport draws and how it colours it, the
/// last tab size, the Tool Library's units, where each project exports,
/// the sizes dragged, the snapping and drawing-tool settings, and the
/// machine new projects start with. The rest (the recent files, the
/// window's place, the panels and the sections) the app also changes by
/// itself.
fn user_set(file: &GuiPrefs) -> impl PartialEq + '_ {
    (
        file.theme,
        file.visibility,
        file.colour,
        file.tab,
        file.library_units,
        &file.export_dirs,
        &file.sizes,
        &file.snap,
        &file.drawing,
        &file.text,
        file.shape,
        &file.machine,
    )
}

/// The shortcuts read anywhere outside a sheet, even in a field: the
/// file and history commands of [`keyboard::SHORTCUTS`] (capability 54).
/// The selection's are the Viewport's (`viewport::keys`). ⌘ on macOS, Ctrl
/// elsewhere.
fn shortcuts(ctx: &egui::Context, app: &App) -> Vec<Action> {
    // Most modifiers first, so Shift Ctrl S is never Ctrl S as well.
    let mut table: Vec<&keyboard::Shortcut> = keyboard::SHORTCUTS
        .iter()
        .filter(|s| s.scope == keyboard::Scope::Anywhere)
        .collect();
    table.sort_by_key(|s| std::cmp::Reverse(modifier_count(s.modifiers)));
    let mut pressed = Vec::new();
    ctx.input_mut(|input| {
        for shortcut in table {
            if keyboard::consume(input, shortcut.command) > 0 {
                pressed.push(shortcut.command);
            }
        }
    });
    pressed
        .into_iter()
        .filter_map(|command| shortcut_action(app, command))
        .collect()
}

/// How many modifiers `modifiers` holds.
fn modifier_count(modifiers: Modifiers) -> usize {
    [modifiers.command, modifiers.shift, modifiers.alt]
        .into_iter()
        .filter(|held| *held)
        .count()
}

/// What `command` asks of the app now, as its key and its menu row both
/// run it; `None` when it has nothing to act on (no selection, nothing
/// visible). The nudges and Escape are the Viewport's (`viewport::keys`).
pub(crate) fn shortcut_action(app: &App, command: Shortcut) -> Option<Action> {
    let project = app.project();
    let selected = app.selection().instances();
    // Pictures alone take the Pictures rows' commands; with shapes, Hide,
    // Show, Lock and Delete take both, and what only shapes have takes
    // the shapes (capability 58b).
    let pictures = app.selected_pictures();
    let on_selection = |item: dc_app::tree::MenuItem| {
        dc_app::items::menu_command(project, item, selected, pictures)
            .or_else(|| {
                (!selected.is_empty())
                    .then(|| dc_app::tree::menu_command(project, item, selected))
                    .flatten()
            })
            // Duplicate makes copies as Linked Copies says.
            .map(|command| Action::run(command.linking(app.prefs().copy_link)))
    };
    // The Arrange group's own action on a selection; with every shape
    // locked it runs to say so in the status bar (acceptance 66).
    let arrange = |action| (!selected.is_empty()).then_some(Action::Arrange(action));
    match command {
        Shortcut::New => Some(Action::New),
        Shortcut::Open => Some(Action::Open),
        Shortcut::Save => Some(Action::Save),
        Shortcut::SaveAs => Some(Action::SaveAs),
        Shortcut::Import => Some(Action::ImportDrawing),
        // The export is the Export step's: the command opens it.
        Shortcut::Export => Some(Action::GoTo(Step::Export)),
        Shortcut::Quit => Some(Action::Quit),
        Shortcut::Undo => app.can_undo().then_some(Action::Undo),
        Shortcut::Redo => app.can_redo().then_some(Action::Redo),
        // The visible shapes and the visible, unlocked pictures
        // (capability 58b).
        Shortcut::SelectAll => {
            let all = dc_app::items::select_all(project);
            (!all.is_empty()).then_some(Action::Select(all))
        }
        Shortcut::Cut => (!selected.is_empty()).then_some(Action::Cut),
        Shortcut::Copy => (!selected.is_empty()).then_some(Action::Copy),
        Shortcut::Paste => app.can_paste().then_some(Action::Paste(PasteAt::Pointer)),
        Shortcut::Duplicate => on_selection(dc_app::tree::MenuItem::Duplicate),
        Shortcut::Group => {
            dc_app::tree::menu_command(project, dc_app::tree::MenuItem::Group, selected)
                .map(Action::run)
        }
        Shortcut::Ungroup => {
            dc_app::tree::menu_command(project, dc_app::tree::MenuItem::Ungroup, selected)
                .map(Action::run)
        }
        Shortcut::Delete => {
            // Selected tabs (#546) delete as one step, like shapes.
            let tabs = app.selection().tabs();
            if tabs.is_empty() {
                on_selection(dc_app::tree::MenuItem::Delete)
            } else {
                Some(Action::run(dc_app::Command::DeleteTabs(tabs.to_vec())))
            }
        }
        Shortcut::Hide => on_selection(dc_app::tree::MenuItem::Hide),
        Shortcut::Show => on_selection(dc_app::tree::MenuItem::Show),
        Shortcut::Lock if !pictures.is_empty() => {
            dc_app::items::toggle_locked(project, selected, pictures).map(Action::run)
        }
        Shortcut::Lock => dc_app::tree::toggle_locked(project, selected).map(Action::run),
        Shortcut::Rename => selected
            .first()
            .cloned()
            .map(Action::Rename)
            .or_else(|| pictures.first().cloned().map(Action::RenamePicture)),
        Shortcut::RotateClockwise => arrange(dc_app::arrange::Action::RotateClockwise),
        Shortcut::RotateAnticlockwise => arrange(dc_app::arrange::Action::RotateAnticlockwise),
        Shortcut::FlipHorizontal => arrange(dc_app::arrange::Action::FlipHorizontal),
        Shortcut::FlipVertical => arrange(dc_app::arrange::Action::FlipVertical),
        Shortcut::FitView => Some(Action::FitView),
        Shortcut::ZoomToSelection => {
            (!selected.is_empty() || !pictures.is_empty()).then_some(Action::ZoomToSelection)
        }
        Shortcut::GoToDesign => Some(Action::GoTo(Step::Design)),
        Shortcut::GoToStock => Some(Action::GoTo(Step::Stock)),
        Shortcut::GoToTools => Some(Action::GoTo(Step::Tools)),
        Shortcut::GoToOperations => Some(Action::GoTo(Step::Operations)),
        Shortcut::GoToSimulate => Some(Action::GoTo(Step::Simulate)),
        Shortcut::GoToExport => Some(Action::GoTo(Step::Export)),
        // The Simulate step's: they act there and nowhere else
        // ([`Shell::run`]).
        Shortcut::SimPlayPause => Some(Action::Sim(SimAct::PlayPause)),
        Shortcut::SimPrevious => Some(Action::Sim(SimAct::Previous)),
        Shortcut::SimNext => Some(Action::Sim(SimAct::Next)),
        Shortcut::SimStepBack => Some(Action::Sim(SimAct::StepMoves(-1))),
        Shortcut::SimStepForward => Some(Action::Sim(SimAct::StepMoves(1))),
        Shortcut::SimStepBackTen => Some(Action::Sim(SimAct::StepMoves(-10))),
        Shortcut::SimStepForwardTen => Some(Action::Sim(SimAct::StepMoves(10))),
        Shortcut::SimSlower => Some(Action::Sim(SimAct::Slower)),
        Shortcut::SimFaster => Some(Action::Sim(SimAct::Faster)),
        Shortcut::ViewHome => Some(Action::Sim(SimAct::View(dc_app::sim::View3::Home))),
        Shortcut::ViewTop => Some(Action::Sim(SimAct::View(dc_app::sim::View3::Top))),
        Shortcut::ViewFront => Some(Action::Sim(SimAct::View(dc_app::sim::View3::Front))),
        Shortcut::ViewRight => Some(Action::Sim(SimAct::View(dc_app::sim::View3::Right))),
        // Only a two-sided stock has an underside to look up at: with
        // one side the key does nothing and its menu row is off.
        Shortcut::ViewBottom => app
            .project()
            .stock
            .sides
            .flip()
            .map(|flip| Action::Sim(SimAct::View(dc_app::sim::View3::Bottom(flip)))),
        Shortcut::SelectTool => Some(Action::Arm(dc_app::Tool::Select)),
        Shortcut::EditNodes => Some(Action::Arm(dc_app::Tool::Nodes)),
        Shortcut::Measure => Some(Action::Arm(dc_app::Tool::Measure)),
        // Only the Edit nodes tool has a path to break.
        Shortcut::BreakPath => (app.tool() == dc_app::Tool::Nodes).then_some(Action::Tool(
            dc_app::tool::Event::Node(dc_app::tool::NodeAction::Break),
        )),
        Shortcut::Offset => (!selected.is_empty()).then_some(Action::Arm(dc_app::Tool::Adjust(
            dc_app::tool::Adjust::Offset,
        ))),
        Shortcut::Join => (selected.len() > 1).then_some(Action::Arm(dc_app::Tool::Adjust(
            dc_app::tool::Adjust::Join,
        ))),
        Shortcut::DrawLine
        | Shortcut::DrawArc
        | Shortcut::DrawSpline
        | Shortcut::DrawRectangle
        | Shortcut::DrawCircle
        | Shortcut::DrawEllipse
        | Shortcut::DrawPolygon
        | Shortcut::DrawSlot
        | Shortcut::DrawText => {
            keyboard::drawing_of(command).map(|drawing| Action::Arm(dc_app::Tool::Draw(drawing)))
        }
        Shortcut::ToggleSnapping => {
            let mut snap = app.prefs().snap.clone();
            snap.enabled = !snap.enabled;
            Some(Action::SetSnap(snap))
        }
        // On, or off again: the key and the button toggle it.
        Shortcut::TabTool => Some(Action::Arm(if app.tool() == dc_app::Tool::Tab {
            dc_app::Tool::Select
        } else {
            dc_app::Tool::Tab
        })),
        Shortcut::Nudge | Shortcut::NudgeCoarse | Shortcut::NudgeFine | Shortcut::Escape => None,
    }
}

/// The shortcut text a menu row or hint shows for `action`'s binding.
pub(crate) fn shortcut_text(ctx: &egui::Context, modifiers: Modifiers, key: Key) -> String {
    let text = ctx.format_shortcut(&KeyboardShortcut::new(modifiers, key));
    // egui names these keys in words (`OpenBracket`); a menu row shows
    // what is on the key.
    match keyboard::key_symbol(key) {
        Some(symbol) => text.replace(key.name(), symbol),
        None => text,
    }
}

/// What the frame's widgets read: the app and the shell's view state.
pub(crate) struct FrameState<'a> {
    pub app: &'a App,
    pub prefs: &'a Prefs,
    pub display_name: String,
    /// Whether the Viewport shows the start screen: nothing has been done
    /// to the project (`steps::untouched`) and the Design step is open.
    pub show_empty: bool,
    /// The start screen's example cards, each with its thumbnail.
    pub examples: &'a [(Example, Thumbnail)],
    /// The recent files that still exist, for the start screen.
    pub recent: &'a [PathBuf],
    /// The step whose panel shows.
    pub step: Step,
    /// Where the Simulate step's playback is, for its panel's rows.
    pub sim: SimFrame,
    /// The steps' states, as the rail marks them.
    pub states: steps::States,
    /// What the steps read that the project does not hold.
    pub session: steps::Session,
    /// The status bar's cells, which the header's generation chip and
    /// the rail's count read too.
    pub cells: dc_app::status::StatusBar,
    /// The tool the Tools step shows in the Inspector.
    pub tool: Option<dc_project::ToolId>,
    /// Whether the Warnings drawer is open, for View ▸ Warnings.
    pub warnings_open: bool,
    /// The operation whose carve note the drawer scrolls to this frame.
    pub note_target: Option<&'a dc_project::OperationId>,
    /// The drawer row a field's problem glyph opened the drawer at,
    /// drawn selected.
    pub finding: Option<&'a dc_app::warnings::RowKey>,
    /// Whether the drawer scrolls to [`Self::finding`] this frame.
    pub finding_scroll: bool,
    /// The estimates' settings, for the status bar's total and an
    /// operation row's hover (capability 78).
    pub estimate: &'a EstimateConfig,
    /// Whether this project has been exported, so File ▸ Save Setup
    /// Sheet… has a sheet to save.
    pub setup_sheet: bool,
    /// The Export step's choices, plan and last result.
    pub export: &'a panels::export::Export,
    /// The watch on the models' files: the line that says what an
    /// update did.
    pub links: &'a super::links::Poller,
    /// The frame's time on the window's clock, seconds.
    pub now_s: f64,
    /// The tool library as last read, for the bits *Add rest rough*
    /// offers (rest-rough addendum, capability 245).
    pub tool_library: Option<&'a dc_library::Library>,
}

impl FrameState<'_> {
    /// Whether target editing is on (capability 67; `experience.md`,
    /// section 8, "Target editing"): every part of the window but the
    /// Viewport and the Design Tree, which the step panel then shows,
    /// draws dimmed and takes no clicks.
    pub(crate) fn inert(&self) -> bool {
        self.app.target_editing().is_some()
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        theme::follow(&ctx, self.app.prefs().theme);
        // The backdrop, under every panel: the gaps the panels leave
        // between their frames show it.
        ui.painter().rect_filled(
            ui.max_rect(),
            0.0,
            theme::Palette::current(ui).surface_window,
        );
        // What the worker finished since the last frame, before anything
        // reads the results.
        self.worker.tick(&mut self.app, Instant::now());
        // The simulation's progress and result, likewise, and what the
        // Simulate step shows of them.
        let simulating = self.step == Step::Simulate;
        self.sim_worker.tick(&mut self.app, false);
        if simulating {
            self.sim.follow(&self.app);
        }
        // The picture a sheet waits for, when it has landed; look again
        // soon while it has not.
        if self.poll_picture() {
            ctx.request_repaint_after(worker::POLL);
        }
        // The open file dialog's answer, likewise (#731).
        if self.poll_dialog(&ctx) {
            ctx.request_repaint_after(worker::POLL);
        }
        self.follow_project(&ctx);
        // The models' files (phase 7): looked at when the project opens,
        // when the window gains the focus and every two seconds while it
        // has it; read off this thread. A file that is followed is taken
        // here, never while the Export step is open or an operation's
        // targets are being edited.
        let (now_s, focused) = ctx.input(|i| (i.time, i.focused));
        let held = self.step == Step::Export || self.app.target_editing().is_some();
        let links = self.links.tick(&mut self.app, now_s, focused, held);
        if links.message.is_some() {
            self.message = links.message;
        }
        if let Some(after) = links.repaint {
            ctx.request_repaint_after(after);
        }
        self.disarm_hidden_picks(&ctx);
        let mut actions = Vec::new();
        self.read_input(&ctx, &mut actions);
        // The keys' actions come first in the list.
        let keyed = actions.len();
        // The export's plan is built while its step shows, off this
        // thread; look again soon while it is on its way.
        if self.step == Step::Export
            && self
                .export
                .tick(&self.app, dreamcarve_shell::clock::today_utc())
        {
            ctx.request_repaint_after(panels::export::POLL);
        }

        let size = ctx.content_rect().size();
        let pointer = self
            .viewport
            .read_pointer(&ctx, self.layout.viewport, &self.app);
        // Each part of the window's rectangle, for Tab's walk
        // (`shell::focus`).
        let mut regions: Vec<(Region, Rect)> = Vec::new();
        // A drawing tool needs the stock to draw on: the start screen
        // stands aside for it.
        let show_empty = steps::untouched(&self.app)
            && self.step == Step::Design
            && self.app.tool() == dc_app::Tool::Select;
        if show_empty && self.thumbnails.is_empty() {
            // Once, when the start screen first shows: never per frame.
            self.thumbnails = Example::ALL
                .into_iter()
                .map(|example| (example, example.thumbnail()))
                .collect();
        }
        if show_empty && self.recent.0 != self.app.prefs().recent {
            let listed = self.app.prefs().recent.clone();
            let existing = listed.iter().filter(|p| p.is_file()).cloned().collect();
            self.recent = (listed, existing);
        }
        // Asked for by the last frame's message cell: scrolled to once.
        let note_target = if self.warnings_open {
            self.note_target.take()
        } else {
            None
        };
        let finding_scroll = self.warnings_open && std::mem::take(&mut self.finding_scroll);
        let finding = self.finding.clone();
        let cells = dc_app::status::cells(
            &self.app,
            &dc_app::status::Inputs {
                drag: pointer.drag.as_deref(),
                hover: pointer
                    .hover
                    .as_ref()
                    .map(|(name, locked)| (name.as_str(), *locked)),
                message: self.message.as_deref(),
                estimate: &self.estimate,
            },
        );
        let state = FrameState {
            app: &self.app,
            prefs: self.app.prefs(),
            display_name: self.display_name(),
            show_empty,
            examples: &self.thumbnails,
            recent: &self.recent.1,
            step: self.step,
            sim: self.sim.frame_info(),
            states: self.states,
            session: self.session(),
            cells,
            tool: panels::tools::selected(&ctx, self.app.project()),
            warnings_open: self.warnings_open,
            note_target: note_target.as_ref(),
            finding: finding.as_ref(),
            finding_scroll,
            estimate: &self.estimate,
            setup_sheet: self.setup_sheet.is_some(),
            export: &self.export,
            links: &self.links,
            now_s,
            tool_library: self.tool_library.as_ref(),
        };
        focus::mark(ui, Region::Header);
        regions.push((Region::Header, header::bar(ui, &state, &mut actions)));
        focus::mark(ui, Region::Status);
        regions.push((Region::Status, status::bar(ui, &state, &mut actions)));
        focus::mark(ui, Region::Rail);
        let rail = rail::show(ui, &state, &mut actions);
        regions.push((Region::Rail, rail));
        let step_panel = state.prefs.panels.left_open.then(|| {
            focus::mark(ui, Region::Step);
            panels::side::step_panel(ui, &state, size, &mut actions)
        });
        regions.extend(step_panel.map(|shown| (Region::Step, shown.card)));
        // In a window too narrow for all four regions the Inspector lies
        // over the Viewport, drawn after it.
        let inspecting = panels::side::inspecting(&state).is_some();
        let overlaid = size.x < MIN_WINDOW.x;
        let docked = (inspecting && !overlaid).then(|| {
            focus::mark(ui, Region::Inspector);
            panels::side::inspector(ui, &state, size, step_panel.map(|s| s.width), &mut actions)
        });
        let margins = viewport::Margins {
            left: step_panel.map_or(theme::GAP_PX, |_| panels::side::HALF_GAP_PX),
            right: docked.map_or(theme::GAP_PX, |_| panels::side::HALF_GAP_PX),
            overlay_right: if inspecting && overlaid {
                panels::side::overlay_width(&state)
            } else {
                0.0
            },
            overlay_bottom: if self.warnings_open {
                panels::warnings::reserve(&ctx)
            } else {
                0.0
            },
        };
        focus::mark(ui, Region::Viewport);
        // The Simulate step has the stock in 3D (phase 6, capability
        // 107); every other step the 2D Viewport, as phase 5 left it.
        let viewport = if state.step == Step::Simulate && !state.inert() {
            sim::show(ui, &state, &mut self.sim, margins, &mut actions)
        } else {
            viewport::show(ui, &state, &mut self.viewport, margins, &mut actions)
        };
        regions.push((Region::Viewport, viewport));
        // The Warnings drawer, a card over the bottom of the Viewport's.
        let drawer = self.warnings_open.then(|| {
            focus::mark(ui, Region::Drawer);
            panels::warnings::drawer(ui, &state, viewport, margins.overlay_right, &mut actions)
        });
        regions.extend(drawer.map(|card| (Region::Drawer, card)));
        let floating = (inspecting && overlaid).then(|| {
            focus::mark(ui, Region::Inspector);
            panels::side::inspector_over(ui, &state, viewport, &mut actions)
        });
        let inspector = docked.map(|shown| shown.card).or(floating);
        regions.extend(inspector.map(|card| (Region::Inspector, card)));
        focus::mark_end(ui);
        if self.sheet.is_some() {
            panels::unsaved::sheet(&ctx, self.app.strings(), &state.display_name, &mut actions);
        } else if let Some(sheet) = self.library.as_mut() {
            panels::library::show(&ctx, &self.app, &state.display_name, sheet, &mut actions);
        } else if let Some(sheet) = self.import.as_mut() {
            panels::import::show(
                &ctx,
                self.app.strings(),
                (self.app.project(), self.app.prefs()),
                sheet,
                &mut actions,
            );
        } else if let Some(sheet) = self.picture.as_mut() {
            panels::picture::show(
                &ctx,
                self.app.strings(),
                self.app.project().display_units,
                sheet,
                &mut actions,
            );
        } else if let Some(sheet) = self.model.as_mut() {
            panels::model::show(
                &ctx,
                self.app.strings(),
                self.app.project(),
                self.sim.render_state(),
                sheet,
                &mut actions,
            );
        } else if let Some(done) = self.export.result_sheet() {
            // What an export wrote (capability 77a).
            panels::result::sheet(
                &ctx,
                self.app.strings(),
                &done.result,
                done.instructions,
                &mut actions,
            );
        }
        // A field's problem glyph was clicked: the drawer, at its row.
        if let Some(row) = crate::widgets::problem::take_opened(&ctx) {
            actions.push(Action::ShowFinding(row));
        }
        self.focus = focus::finish(ui, regions);

        // The widths the user dragged the panels to are preferences. The
        // Export step's wider panel is its own, kept for the session. A
        // width that moves with the pointer down is the user's doing; one
        // the window's size gave is not.
        let dragging = ctx.input(|i| i.pointer.primary_down());
        let before = self.app.prefs().panels;
        if let Some(shown) = step_panel.filter(|shown| !shown.export) {
            self.app.prefs_mut().panels.left_width = f64::from(shown.width);
        }
        if let Some(shown) = docked {
            self.app.prefs_mut().panels.right_width = f64::from(shown.width);
        }
        if dragging && self.app.prefs().panels != before {
            self.prefs_touched = true;
        }
        self.layout = Layout {
            rail,
            step_panel: step_panel.map(|shown| shown.card),
            inspector,
            viewport,
            drawer,
            window: size,
        };

        let selected = dc_app::status::selected_operation(&self.app).cloned();
        let said = self.message.clone();
        // In target editing only the mode's own actions run, whatever a
        // panel or a key raised (capability 67).
        let editing_targets = self.app.target_editing().is_some();
        // A field a command's key made write its text is written before
        // the command runs: Undo then takes the typed value back, and
        // Save saves it.
        if crate::widgets::unit_field::flushed(&ctx) {
            actions.rotate_left(keyed);
        }
        for action in actions {
            // While a file dialog is open the window runs nothing: the
            // answer finishes the command that asked, on the project as
            // it was (#731).
            if self.asking.is_some() {
                break;
            }
            if !editing_targets || action.in_target_editing() {
                self.run(&ctx, action);
            }
        }
        if self.asking.is_some() {
            dialog_scrim(&ctx);
        }
        // The operation row under the pointer previews its targets.
        let hovered = panels::operations::take_hovered(&ctx);
        if self.app.previewed() != hovered.as_ref() {
            self.app.preview_targets(hovered);
            ctx.request_repaint();
        }
        // Capability 50b: choosing an operation is newer than the last
        // message, so the message cell shows its carve summary; a message
        // said in the same frame stays.
        let now = dc_app::status::selected_operation(&self.app);
        if now.is_some() && now != selected.as_ref() && self.message == said {
            self.message = None;
        }
        // Post the next work once the frame's edits have settled; look
        // again soon while any is out or waiting.
        if self.worker.tick(&mut self.app, Instant::now()) {
            ctx.request_repaint_after(worker::POLL);
        }
        // The simulation follows the toolpaths, while its step shows.
        if self
            .sim_worker
            .tick(&mut self.app, self.step == Step::Simulate)
        {
            ctx.request_repaint_after(worker::POLL);
        }
        // What a rough could not reach: what the panels showed this frame
        // is what is wanted; the rest is stopped (rest-rough addendum,
        // capability 246). Its threads wake the window when done.
        let asks = panels::reach::take(&ctx);
        self.app.want_reach(&asks);
        self.reach_worker.tick(&mut self.app);
        self.update_title(&ctx);
        self.record_window(&ctx);
        // Once a drag is over: a panel divider writes once, not per frame.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.persist(false);
        }
    }

    fn on_exit(&mut self) {
        self.persist(true);
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        let palette = if visuals.dark_mode {
            &theme::DARK
        } else {
            &theme::LIGHT
        };
        palette.surface_window.to_normalized_gamma_f32()
    }
}
