// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! File dialogs answered later (#731). The native dialogs run on a thread
//! of their own, never inside winit's event handler, where a modal panel
//! let winit re-enter its handler and abort the app on macOS. The shell
//! asks, keeps working frames while the dialog is up, and finishes what
//! asked when the answer lands. These tests stand in for the native
//! dialogs with [`LaterDialogs`], whose answers the test sends.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use common::{command_key, copy_fixture, fixture, scratch, shift_command_key};
use dreamcarve_app::{Ask, Dialogs, Options, Reply, Shell};
use dreamcarve_shell::Paths;
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

/// Dialogs that answer later, as the native ones do: each ask is
/// recorded and left open until the test sends its answer.
#[derive(Debug, Clone, Default)]
struct LaterDialogs {
    asked: Arc<Mutex<Vec<String>>>,
    open: Arc<Mutex<Option<Sender<Option<PathBuf>>>>>,
}

impl LaterDialogs {
    /// The dialogs asked so far, by name.
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    /// Answers the open dialog with `path`; `None` is a cancel.
    fn reply(&self, path: Option<&Path>) {
        let send = self.open.lock().unwrap().take().expect("a dialog is open");
        send.send(path.map(Path::to_path_buf)).unwrap();
    }
}

impl Dialogs for LaterDialogs {
    fn open_project(&mut self, _title: &str) -> Option<PathBuf> {
        panic!("asked through `ask`")
    }

    fn save_project(&mut self, _title: &str, _file_name: &str) -> Option<PathBuf> {
        panic!("asked through `ask`")
    }

    fn open_drawing(&mut self, _title: &str) -> Option<PathBuf> {
        panic!("asked through `ask`")
    }

    fn ask(&mut self, ask: Ask) -> Reply {
        let name = match ask {
            Ask::OpenProject { .. } => "open_project".to_owned(),
            Ask::SaveProject { file_name, .. } => format!("save_project {file_name}"),
            Ask::OpenDrawing { .. } => "open_drawing".to_owned(),
            Ask::OpenPicture { .. } => "open_picture".to_owned(),
            Ask::OpenModel { .. } => "open_model".to_owned(),
            Ask::OpenLibrary { .. } => "open_library".to_owned(),
            Ask::OpenFont { .. } => "open_font".to_owned(),
            Ask::SaveLibrary { file_name, .. } => format!("save_library {file_name}"),
            Ask::ExportFolder { .. } => "export_folder".to_owned(),
            Ask::SaveSetupSheet { file_name, .. } => format!("save_setup_sheet {file_name}"),
        };
        self.asked.lock().unwrap().push(name);
        let (send, answer) = mpsc::channel();
        let mut open = self.open.lock().unwrap();
        assert!(open.is_none(), "one dialog at a time");
        *open = Some(send);
        Reply::Later(answer)
    }
}

fn harness(
    config: &Path,
    open: Option<PathBuf>,
    dialogs: &LaterDialogs,
) -> Harness<'static, Shell> {
    let options = Options {
        config: Some(Paths::in_dir(config.to_path_buf())),
        open,
        dialogs: Box::new(dialogs.clone()),
        sources: Arc::new(dreamcarve_app::NativeSources),
    };
    common::harness(options, 1280.0, 900.0)
}

/// Waits until generation is over and the Export step's plan is ready.
fn settle_export(h: &mut Harness<'_, Shell>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    while h.state().app().generation().busy()
        || h.state().worker_busy()
        || h.state().export_planning()
    {
        assert!(std::time::Instant::now() < deadline, "the export settles");
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run();
}

/// The plaque example, untitled and so with no export folder, generated
/// and planned on the Export step.
fn plaque_on_export(config: &Path, dialogs: &LaterDialogs) -> Harness<'static, Shell> {
    let mut h = harness(config, None, dialogs);
    h.get_by_role_and_label(Role::Button, "Plaque").click();
    h.run();
    settle_export(&mut h);
    assert_eq!(h.state().app().source(), None);
    h
}

fn press_export(h: &mut Harness<'_, Shell>) {
    h.get_by_role_and_label(Role::Button, "Export G-code")
        .click();
    h.run();
}

/// A change to the project, so it has unsaved changes and an undo step.
fn widen_stock(h: &mut Harness<'_, Shell>) {
    let stock = h.state().app().project().stock.clone();
    let wider = dc_app::Command::SetStock(dc_project::Stock {
        width_mm: stock.width_mm + 10.0,
        ..stock
    });
    h.state_mut().app_mut().run(wider).unwrap();
    h.run();
}

/// *Export G-code* on a project with no folder asks for one; the dialog
/// stays open across frames with nothing written, and the folder answered
/// later gets the programs.
#[test]
fn a_folder_answered_later_exports_there() {
    let dir = scratch("later-export");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let dialogs = LaterDialogs::default();
    let mut h = plaque_on_export(&dir.join("config"), &dialogs);

    press_export(&mut h);
    h.run();
    assert_eq!(dialogs.asked(), ["export_folder"]);
    assert!(h.state().asking(), "the dialog is still open");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0, "nothing yet");

    dialogs.reply(Some(&out));
    h.run();
    assert!(!h.state().asking());
    let written: Vec<_> = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(written.len() > 1, "a program per tool: {written:?}");
    assert_eq!(dialogs.asked(), ["export_folder"], "asked once");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The folder dialog cancelled later: nothing written, the step still
/// shows the plan, and no dialog is open.
#[test]
fn a_dialog_cancelled_later_writes_nothing() {
    let dir = scratch("later-cancel");
    let dialogs = LaterDialogs::default();
    let mut h = plaque_on_export(&dir.join("config"), &dialogs);

    press_export(&mut h);
    assert!(h.state().asking());
    dialogs.reply(None);
    h.run();
    assert!(!h.state().asking());
    assert!(
        h.query_by_label("Program Details").is_some(),
        "still the plan"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// While a dialog is open the window runs no action: no second dialog,
/// no undo. The answer then finishes what asked, on the project as it was.
#[test]
fn no_second_dialog_or_action_while_one_is_open() {
    let dir = scratch("later-modal");
    let dialogs = LaterDialogs::default();
    let mut h = harness(&dir.join("config"), Some(fixture("plaque.dcv")), &dialogs);
    widen_stock(&mut h);
    let edited = h.state().app().project().clone();

    shift_command_key(&h, egui::Key::S);
    h.run();
    assert_eq!(dialogs.asked(), ["save_project plaque.dcv"]);
    command_key(&h, egui::Key::O);
    h.run();
    shift_command_key(&h, egui::Key::S);
    h.run();
    command_key(&h, egui::Key::Z);
    h.run();
    assert_eq!(dialogs.asked().len(), 1, "no second dialog");
    assert_eq!(h.state().app().project(), &edited, "no undo");

    dialogs.reply(None);
    h.run();
    assert!(!h.state().asking());
    command_key(&h, egui::Key::Z);
    h.run();
    assert_ne!(h.state().app().project(), &edited, "undo runs again");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// *Save As…* answered later writes the `.dcv` there, which becomes the
/// project's file.
#[test]
fn save_as_answered_later_saves_there() {
    let dir = scratch("later-save-as");
    let plaque = copy_fixture("plaque.dcv", &dir);
    let dialogs = LaterDialogs::default();
    let mut h = harness(&dir.join("config"), Some(plaque), &dialogs);

    shift_command_key(&h, egui::Key::S);
    h.run();
    assert!(h.state().asking());
    dialogs.reply(Some(&dir.join("door")));
    h.run();
    let saved = dir.join("door.dcv");
    assert!(saved.exists(), "{:?}", h.state().message());
    assert_eq!(h.state().app().source(), Some(saved.as_path()));
    assert_eq!(h.state().app().project().name, "door");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An untitled, changed project; *Open*; the unsaved-changes sheet's
/// *Save*. The project stays while the save dialog is open; answered, it
/// is written, and only then is the project to open asked for.
#[test]
fn unsaved_save_waits_for_the_dialog_before_going_on() {
    let dir = scratch("later-unsaved");
    let sign = copy_fixture("sign.dcv", &dir);
    let dialogs = LaterDialogs::default();
    let mut h = harness(&dir.join("config"), None, &dialogs);
    h.get_by_role_and_label(Role::Button, "Plaque").click();
    h.run();
    widen_stock(&mut h);
    let width_mm = h.state().app().project().stock.width_mm;

    command_key(&h, egui::Key::O);
    h.run();
    h.get_by_role(Role::Dialog).get_by_label("Save").click();
    h.run();
    assert_eq!(dialogs.asked(), ["save_project plaque.dcv"]);
    assert!(h.state().app().is_dirty(), "not saved yet");

    let saved = dir.join("plaque.dcv");
    dialogs.reply(Some(&saved));
    h.run();
    assert!(saved.exists(), "{:?}", h.state().message());
    let written = dc_project::load(&std::fs::read(&saved).unwrap()).unwrap();
    assert!(
        (written.project.stock.width_mm - width_mm).abs() < 1e-9,
        "the change is saved"
    );
    assert_eq!(dialogs.asked(), ["save_project plaque.dcv", "open_project"]);

    dialogs.reply(Some(&sign));
    h.run();
    assert_eq!(h.state().app().source(), Some(sign.as_path()));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The Tool Library sheet's *Export library…* answered later writes the
/// library there.
#[test]
fn library_export_answered_later_writes_the_file() {
    let dir = scratch("later-library");
    let config = dir.join("config");
    std::fs::create_dir_all(&config).unwrap();
    let dialogs = LaterDialogs::default();
    let mut h = harness(&config, Some(fixture("plaque.dcv")), &dialogs);
    h.get_by_label("Project").click();
    h.run();
    h.get_by_label("Tool Library…").click();
    h.run();
    h.get_by_role(Role::Dialog)
        .get_by_label("Export library…")
        .click();
    h.run();
    assert_eq!(dialogs.asked(), ["save_library tools.json"]);

    let to = dir.join("mine.json");
    dialogs.reply(Some(&to));
    h.run();
    let text = std::fs::read_to_string(&to).expect("the library written");
    assert!(dc_library::load(text.as_bytes()).is_ok(), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A window on a copy of the relief example in `dir`, on the Design
/// step, with its model selected.
fn relief_selected(dir: &Path, dialogs: &LaterDialogs) -> Harness<'static, Shell> {
    let relief = copy_fixture("relief.dcv", dir);
    relief_window(dir, relief, dialogs)
}

/// A window on the project at `path`, on the Design step, with its first
/// instance, a model, selected.
fn relief_window(dir: &Path, path: PathBuf, dialogs: &LaterDialogs) -> Harness<'static, Shell> {
    let mut h = harness(&dir.join("config"), Some(path), dialogs);
    common::settle(&mut h);
    common::go_to(&mut h, "Design");
    let first = h.state().app().project().instances[0].id.clone();
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![first]));
    h.run();
    h
}

/// Phase 7's dialogs go the same way (#731): *Add model* asks through
/// `ask`, the window waits with the dialog open, and the model sheet
/// opens on the file answered later.
#[test]
fn add_model_answered_later_opens_the_sheet() {
    let dir = scratch("later-add-model");
    let dialogs = LaterDialogs::default();
    let mut h = harness(&dir.join("config"), Some(fixture("plaque.dcv")), &dialogs);
    common::settle(&mut h);
    common::go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::Button, "Add model").click();
    h.run();
    assert_eq!(dialogs.asked(), ["open_model"]);
    assert!(h.state().asking(), "the dialog is still open");
    assert!(h.query_by_role(Role::Dialog).is_none(), "no sheet yet");

    dialogs.reply(Some(&fixture("models/cube.stl")));
    h.run();
    common::settle_picture(&mut h);
    assert!(!h.state().asking());
    let sheet = h.get_by_role(Role::Dialog);
    assert!(sheet.query_by_label("Add model to project").is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// *New from model…* on the start screen, answered later, opens the
/// sheet under its other title.
#[test]
fn new_from_model_answered_later_opens_the_sheet() {
    let dir = scratch("later-new-model");
    let dialogs = LaterDialogs::default();
    let mut h = harness(&dir.join("config"), None, &dialogs);
    h.get_by_role_and_label(Role::Button, "New from model…")
        .click();
    h.run();
    assert_eq!(dialogs.asked(), ["open_model"]);
    assert!(h.state().asking());

    dialogs.reply(Some(&fixture("models/cube.stl")));
    h.run();
    common::settle_picture(&mut h);
    assert!(!h.state().asking());
    let sheet = h.get_by_role(Role::Dialog);
    assert!(sheet.query_by_label("New project from model").is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The model sheet's *Choose…* asks later; the sheet stays while the
/// dialog is open, and a cancel leaves it as it was.
#[test]
fn the_model_sheets_choose_answered_later() {
    let dir = scratch("later-model-choose");
    let dialogs = LaterDialogs::default();
    let mut h = harness(&dir.join("config"), None, &dialogs);
    h.get_by_role_and_label(Role::Button, "New from model…")
        .click();
    h.run();
    dialogs.reply(Some(&fixture("models/cube.stl")));
    h.run();
    common::settle_picture(&mut h);
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::Button, "Choose…")
        .click();
    h.run();
    assert_eq!(dialogs.asked(), ["open_model", "open_model"]);
    assert!(h.state().asking());
    assert!(h.query_by_role(Role::Dialog).is_some(), "the sheet stays");

    dialogs.reply(None);
    h.run();
    assert!(!h.state().asking());
    let sheet = h.get_by_role(Role::Dialog);
    assert!(sheet.query_by_label_contains("cube.stl").is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A model's *Relink…* asks later; while it is open nothing changes,
/// and the file answered is what the model records, as one undo step.
#[test]
fn relink_answered_later_points_the_model_there() {
    let dir = scratch("later-relink");
    let stl = dir.join("tray.stl");
    std::fs::write(&stl, common::box_stl(30.0, 20.0, 10.0)).unwrap();
    let dialogs = LaterDialogs::default();
    let mut h = relief_selected(&dir, &dialogs);
    let before = h.state().app().project().clone();
    h.get_by_role_and_label(Role::Button, "Relink…").click();
    h.run();
    assert_eq!(dialogs.asked(), ["open_model"]);
    assert!(h.state().asking());
    assert_eq!(h.state().app().project(), &before, "nothing yet");

    dialogs.reply(Some(&stl));
    h.run();
    common::settle_sources(&mut h);
    assert!(!h.state().asking());
    let source = h.state().app().project().models[0].source.clone();
    assert_eq!(source.map(|s| s.path), Some("tray.stl".to_owned()));
    assert_eq!(h.state().app().undo_label(), Some("Relink “relief”"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// *Update from file…*, for a model whose path is never opened by
/// itself, asks later; the file answered replaces the model, as one
/// undo step.
#[test]
fn update_from_file_answered_later_takes_the_file() {
    let dir = scratch("later-update-from");
    let taller = dir.join("taller.stl");
    std::fs::write(&taller, common::box_stl(30.0, 20.0, 14.0)).unwrap();
    let mut project = dc_project::load(&std::fs::read(fixture("relief.dcv")).unwrap())
        .unwrap()
        .project;
    project.models[0].source = Some(dc_project::ModelSource {
        path: "//host/share/relief.stl".into(),
        bytes: 1,
        fnv1a_64: "0000000000000000".into(),
        body: 0,
        follow: false,
    });
    let path = dir.join("relief.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let dialogs = LaterDialogs::default();
    let mut h = relief_window(&dir, path, &dialogs);
    h.get_by_role_and_label(Role::Button, "Update from file…")
        .click();
    h.run();
    assert_eq!(dialogs.asked(), ["open_model"]);
    assert!(h.state().asking());

    dialogs.reply(Some(&taller));
    h.run();
    common::settle_sources(&mut h);
    assert!(!h.state().asking());
    assert_eq!(h.state().app().undo_label(), Some("Update model “relief”"));
    std::fs::remove_dir_all(&dir).unwrap();
}
