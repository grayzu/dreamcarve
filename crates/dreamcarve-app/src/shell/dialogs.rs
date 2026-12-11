// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The file dialogs: the OS's, through `rfd`, or a test's stand-ins.
//!
//! A native dialog never runs inside the window's frame (#731). The frame
//! runs inside winit's event handler, and a modal panel run there spins a
//! nested run loop. On macOS that loop runs the events winit queued
//! meanwhile (a drag over the window, a resize) while the handler is
//! still busy, and winit aborts the app (rust-windowing/winit#3992).
//! So [`NativeDialogs`] runs each dialog on a thread of its own and
//! answers [`Reply::Later`]. On macOS `rfd` hands the panel to the main
//! queue, which the run loop drains outside winit's handler. The shell
//! polls for the answer each frame.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use dc_app::{StrKey, Strings};

/// A file dialog to show: which one, and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// A project to open.
    OpenProject {
        /// The dialog's title.
        title: String,
    },
    /// Where to save the project, suggesting `file_name`.
    SaveProject {
        /// The dialog's title.
        title: String,
        /// The name suggested.
        file_name: String,
    },
    /// A drawing to import.
    OpenDrawing {
        /// The dialog's title.
        title: String,
    },
    /// A picture to add: a PNG or a JPEG.
    OpenPicture {
        /// The dialog's title.
        title: String,
    },
    /// A model to add, or a model's file to relink or update from
    /// (phase 7): a mesh (STL, OBJ, 3MF) or a picture of heights (PNG,
    /// JPEG, TIFF).
    OpenModel {
        /// The dialog's title.
        title: String,
    },
    /// A tool library to import.
    OpenLibrary {
        /// The dialog's title.
        title: String,
    },
    /// A font file to add.
    OpenFont {
        /// The dialog's title.
        title: String,
    },
    /// Where to export the tool library, suggesting `file_name`.
    SaveLibrary {
        /// The dialog's title.
        title: String,
        /// The name suggested.
        file_name: String,
    },
    /// The folder to export G-code to, starting in `start`.
    ExportFolder {
        /// The dialog's title.
        title: String,
        /// The folder the dialog starts in.
        start: Option<PathBuf>,
    },
    /// Where to save the setup sheet, suggesting `file_name` in `dir`.
    SaveSetupSheet {
        /// The dialog's title.
        title: String,
        /// The folder the dialog starts in.
        dir: PathBuf,
        /// The name suggested.
        file_name: String,
    },
}

impl Ask {
    /// Shows this dialog through `dialogs`' own method for it, and waits
    /// for the answer.
    pub fn show<D: Dialogs + ?Sized>(&self, dialogs: &mut D) -> Option<PathBuf> {
        match self {
            Self::OpenProject { title } => dialogs.open_project(title),
            Self::SaveProject { title, file_name } => dialogs.save_project(title, file_name),
            Self::OpenDrawing { title } => dialogs.open_drawing(title),
            Self::OpenPicture { title } => dialogs.open_picture(title),
            Self::OpenModel { title } => dialogs.open_model(title),
            Self::OpenLibrary { title } => dialogs.open_library(title),
            Self::OpenFont { title } => dialogs.open_font(title),
            Self::SaveLibrary { title, file_name } => dialogs.save_library(title, file_name),
            Self::ExportFolder { title, start } => dialogs.export_folder(title, start.as_deref()),
            Self::SaveSetupSheet {
                title,
                dir,
                file_name,
            } => dialogs.save_setup_sheet(title, dir, file_name),
        }
    }
}

/// How a dialog answers: the path chosen, `None` when cancelled.
#[derive(Debug)]
pub enum Reply {
    /// Answered already.
    Now(Option<PathBuf>),
    /// Still open: the answer arrives on this channel. A channel closed
    /// with no answer is a cancel.
    Later(Receiver<Option<PathBuf>>),
    /// The dialog could not be shown, and why.
    Failed(String),
}

/// The native file dialogs, or a test's stand-ins.
pub trait Dialogs {
    /// Shows `ask`. By default it calls the dialog's own method below and
    /// answers [`Reply::Now`]; the native dialogs answer
    /// [`Reply::Later`], from a thread of their own.
    fn ask(&mut self, ask: Ask) -> Reply {
        Reply::Now(ask.show(self))
    }
    /// Asks for a project to open.
    fn open_project(&mut self, title: &str) -> Option<PathBuf>;
    /// Asks where to save the project, suggesting `file_name`.
    fn save_project(&mut self, title: &str, file_name: &str) -> Option<PathBuf>;
    /// Asks for a drawing to import.
    fn open_drawing(&mut self, title: &str) -> Option<PathBuf>;
    /// Asks for a picture to add: a PNG or a JPEG.
    fn open_picture(&mut self, _title: &str) -> Option<PathBuf> {
        None
    }
    /// Asks for a model to add: a mesh (STL, OBJ, 3MF) or a picture of
    /// heights (PNG, JPEG, TIFF).
    fn open_model(&mut self, _title: &str) -> Option<PathBuf> {
        None
    }
    /// Asks for a tool library to import: a Fusion `.tools` or `.json`,
    /// or a DreamCarve library.
    fn open_library(&mut self, _title: &str) -> Option<PathBuf> {
        None
    }
    /// Asks for a font file to add: a `.ttf` or an `.otf`.
    fn open_font(&mut self, _title: &str) -> Option<PathBuf> {
        None
    }
    /// Asks where to export the tool library, suggesting `file_name`.
    fn save_library(&mut self, _title: &str, _file_name: &str) -> Option<PathBuf> {
        None
    }
    /// Asks for the folder to export G-code to, starting in `start`.
    fn export_folder(&mut self, _title: &str, _start: Option<&Path>) -> Option<PathBuf> {
        None
    }
    /// Asks where to save the setup sheet, suggesting `file_name` in
    /// `dir`, beside the programs (capability 77b).
    fn save_setup_sheet(&mut self, _title: &str, _dir: &Path, _file_name: &str) -> Option<PathBuf> {
        None
    }
}

/// The OS's open and save dialogs, through `rfd` (design open question 3),
/// each on a thread of its own (#731).
#[derive(Debug, Clone)]
pub struct NativeDialogs {
    project_filter: String,
    drawing_filter: String,
    picture_filter: String,
    model_filter: String,
    library_filter: String,
    setup_sheet_filter: String,
    font_filter: String,
}

impl NativeDialogs {
    /// Dialogs whose filters are named from `strings`.
    #[must_use]
    pub fn new(strings: &Strings) -> Self {
        Self {
            project_filter: strings.get(StrKey::AppDialogProjectFilter).to_owned(),
            drawing_filter: strings.get(StrKey::AppDialogDrawingFilter).to_owned(),
            picture_filter: strings.get(StrKey::AppDialogPictureFilter).to_owned(),
            model_filter: strings.get(StrKey::AppDialogModelFilter).to_owned(),
            library_filter: strings.get(StrKey::AppDialogLibraryFilter).to_owned(),
            setup_sheet_filter: strings.get(StrKey::ExportSetupSheetFilter).to_owned(),
            font_filter: strings.get(StrKey::AppDialogFontFilter).to_owned(),
        }
    }
}

impl Dialogs for NativeDialogs {
    /// Shows `ask` on a thread of its own, never inside the frame: see
    /// the module's documentation.
    fn ask(&mut self, ask: Ask) -> Reply {
        let mut dialogs = self.clone();
        let (send, answer) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("dreamcarve-dialog".to_owned())
            .spawn(move || {
                // The window may have closed meanwhile: then nobody is
                // listening, and that is fine.
                let _ = send.send(ask.show(&mut dialogs));
            });
        match spawned {
            Ok(_) => Reply::Later(answer),
            Err(e) => Reply::Failed(e.to_string()),
        }
    }

    fn open_project(&mut self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(&self.project_filter, &["dcv"])
            .pick_file()
    }

    fn save_project(&mut self, title: &str, file_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(&self.project_filter, &["dcv"])
            .set_file_name(file_name)
            .save_file()
    }

    fn open_drawing(&mut self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(&self.drawing_filter, &["svg", "dxf"])
            .pick_file()
    }

    fn open_picture(&mut self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(&self.picture_filter, &["png", "jpg", "jpeg"])
            .pick_file()
    }

    fn open_model(&mut self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(
                &self.model_filter,
                // An SVG is a layered map; an EPS, a PostScript or a DXF is
                // offered to be refused by name (capability 187).
                &[
                    "stl", "obj", "3mf", "png", "jpg", "jpeg", "tif", "tiff", "svg", "eps", "ps",
                    "dxf",
                ],
            )
            .pick_file()
    }

    fn open_library(&mut self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(&self.library_filter, &["tools", "json"])
            .pick_file()
    }

    fn open_font(&mut self, title: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(&self.font_filter, &["ttf", "otf"])
            .pick_file()
    }

    fn save_library(&mut self, title: &str, file_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(&self.library_filter, &["json"])
            .set_file_name(file_name)
            .save_file()
    }

    fn export_folder(&mut self, title: &str, start: Option<&Path>) -> Option<PathBuf> {
        let dialog = rfd::FileDialog::new().set_title(title);
        match start {
            Some(dir) => dialog.set_directory(dir),
            None => dialog,
        }
        .pick_folder()
    }

    fn save_setup_sheet(&mut self, title: &str, dir: &Path, file_name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(&self.setup_sheet_filter, &["html"])
            .set_directory(dir)
            .set_file_name(file_name)
            .save_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records which method `Ask::show` reached, and with what.
    #[derive(Default)]
    struct Recording(Vec<String>);

    impl Dialogs for Recording {
        fn open_project(&mut self, title: &str) -> Option<PathBuf> {
            self.0.push(format!("open_project {title}"));
            Some(PathBuf::from("p.dcv"))
        }
        fn save_project(&mut self, title: &str, file_name: &str) -> Option<PathBuf> {
            self.0.push(format!("save_project {title} {file_name}"));
            None
        }
        fn open_drawing(&mut self, title: &str) -> Option<PathBuf> {
            self.0.push(format!("open_drawing {title}"));
            None
        }
        fn export_folder(&mut self, title: &str, start: Option<&Path>) -> Option<PathBuf> {
            self.0.push(format!("export_folder {title} {start:?}"));
            None
        }
    }

    #[test]
    fn the_default_ask_answers_now_through_the_dialogs_own_method() {
        let mut dialogs = Recording::default();
        let reply = dialogs.ask(Ask::OpenProject {
            title: "Open".to_owned(),
        });
        assert!(matches!(reply, Reply::Now(Some(ref p)) if p == Path::new("p.dcv")));
        let reply = dialogs.ask(Ask::ExportFolder {
            title: "Folder".to_owned(),
            start: Some(PathBuf::from("out")),
        });
        assert!(matches!(reply, Reply::Now(None)));
        assert_eq!(
            dialogs.0,
            ["open_project Open", "export_folder Folder Some(\"out\")"]
        );
    }
}
