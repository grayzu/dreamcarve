// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's link to its file (`docs/specs/phase-7/design.md`,
//! "Algorithms → Links"; functional spec, capabilities 136 and 137, S27):
//! where the file a project records is, what a shell found there, and
//! what `check`, `export` and the Export step say of a file that has
//! changed. Nothing here touches a disk: a shell stats and reads, and
//! hands over what it found as a [`FileStat`], a
//! [`SourceStamp`](super::SourceStamp) and a [`SourceState`].

use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

pub use dc_project::recorded::{NotFollowed, Recorded, classify, plain_name};
use dc_project::{Model, ModelId, ModelSource, Project};

use super::SourceStamp;
use crate::error::JobError;

/// The code of the warning for a source that has changed (S27).
pub const SOURCE_CHANGED_CODE: &str = "model_source_changed";

/// What a shell found of a model's file, against what the project
/// records of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceState {
    /// The file holds the bytes the model was made from, or nothing is
    /// known of it yet.
    Same,
    /// The file holds other bytes, with this fingerprint.
    Changed(SourceStamp),
    /// The file is not there. Not a problem: the project holds the model
    /// (capability 136).
    Missing,
    /// The file is there and cannot be read, with why.
    Unreadable(String),
    /// The recorded path is one no program opens by itself
    /// ([`locate`]): nothing was looked at. Not a changed source.
    NotFollowed(NotFollowed),
}

/// Where a recorded path is ([`locate`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Located {
    /// A file a shell may look at by itself: below the project's folder,
    /// or an absolute local path. Whether anything is there, and whether
    /// it is a regular file, is the shell's to find.
    File(PathBuf),
    /// A relative path of a project that has no file yet, so no folder.
    NoFolder,
    /// A path that is never opened without the user naming the file.
    NotFollowed(NotFollowed),
}

impl SourceState {
    /// A file with the fingerprint `file`, for a model that records
    /// `source`: the same, or changed.
    #[must_use]
    pub fn of(source: &ModelSource, file: SourceStamp) -> Self {
        if file.is_of(source) {
            Self::Same
        } else {
            Self::Changed(file)
        }
    }
}

/// What the file system says of a file without reading it: enough to
/// tell that it may have changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStat {
    /// The file's length, bytes.
    pub bytes: u64,
    /// When it was last written, where the file system says.
    pub modified: Option<SystemTime>,
}

impl SourceStamp {
    /// Whether this is the fingerprint `source` records.
    #[must_use]
    pub fn is_of(self, source: &ModelSource) -> bool {
        self.bytes == source.bytes && self.hex() == source.fnv1a_64
    }
}

/// The extensions of the files a model is read from, lower case.
const MODEL_EXTENSIONS: [&str; 8] = ["stl", "obj", "3mf", "png", "jpg", "jpeg", "tif", "tiff"];

/// Whether the file named by the last part of `path` is a model file by
/// its name: its last extension, whatever its case, is a mesh's or a
/// height picture's. A name that ends in a dot or a space is not: some
/// systems drop them, and then the name is another.
#[must_use]
pub fn is_model_name(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    if name.ends_with(['.', ' ']) {
        return false;
    }
    name.rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty()
            && MODEL_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
    })
}

/// Whether *Open* may hand the file recorded as `recorded` to the
/// program the system opens it with (functional spec, capability 136).
/// The system runs a file that is a program, and a project file can
/// come from anyone, so all of these must hold: the path is one that is
/// followed ([`classify`]); it names a model file
/// ([`is_model_name`]); and `read_as_model`, this session has read the
/// file there and it read whole as a model. A shell checks the file it
/// finds again before it launches anything.
#[must_use]
pub fn may_open(recorded: &str, read_as_model: bool) -> bool {
    read_as_model
        && !matches!(classify(recorded), Recorded::NotFollowed(_))
        && is_model_name(recorded)
}

/// Where the recorded path `recorded` is: [`classify`] says what it is,
/// and this makes the path, the only code that does. Nothing is looked
/// up on disk, so a refused path is never touched.
///
/// - A path inside the project is `project_dir`, the project file's
///   folder, with each plain name pushed in turn; the result is then
///   checked again to be the folder and those names and nothing else.
/// - An absolute local path is itself where this system calls it
///   absolute. Elsewhere (a `C:\…` read on a Mac, a `/…` on Windows) it
///   is no path of this computer, and is not followed.
#[must_use]
pub fn locate(project_dir: Option<&Path>, recorded: &str) -> Located {
    let parts = match classify(recorded) {
        Recorded::NotFollowed(why) => return Located::NotFollowed(why),
        Recorded::LocalAbsolute(file) => {
            return if file.is_absolute() {
                Located::File(file)
            } else {
                Located::NotFollowed(NotFollowed::Outside)
            };
        }
        Recorded::InsideProject(parts) => parts,
    };
    let Some(folder) = project_dir else {
        return Located::NoFolder;
    };
    let mut file = folder.to_path_buf();
    for part in &parts {
        file.push(part);
    }
    // Belt and braces: whatever a system makes of a pushed name, the
    // result is the folder and one plain component a part, or nothing.
    let inside = file.strip_prefix(folder).is_ok_and(|below| {
        below.components().count() == parts.len()
            && below
                .components()
                .zip(&parts)
                .all(|(component, part)| component == Component::Normal(part.as_ref()))
    });
    if inside {
        Located::File(file)
    } else {
        Located::NotFollowed(NotFollowed::Outside)
    }
}

/// What the model `model` records once it is pointed at the file
/// recorded as `path`, which holds bytes of the fingerprint `file`
/// (*Relink…*, `model relink`). A model that has a source keeps the
/// fingerprint of what it was made from, its body and its Update
/// automatically switch, so a file that holds something else is then
/// offered as a change; a model that had none takes the file's
/// fingerprint, the first body, and the switch off.
#[must_use]
pub fn relinked(model: &Model, path: String, file: SourceStamp) -> ModelSource {
    match &model.source {
        Some(source) => ModelSource {
            path,
            ..source.clone()
        },
        None => ModelSource {
            path,
            bytes: file.bytes,
            fnv1a_64: file.hex(),
            body: 0,
            follow: false,
        },
    }
}

/// `project` with the model `id` pointed at `source`, or at no file.
///
/// # Errors
///
/// [`JobError::UnknownModel`] when the project has no such model.
pub fn relink(
    project: &Project,
    id: &ModelId,
    source: Option<&ModelSource>,
) -> Result<Project, JobError> {
    let mut next = project.clone();
    let model = next
        .models
        .iter_mut()
        .find(|m| m.id == *id)
        .ok_or_else(|| JobError::UnknownModel { id: id.clone() })?;
    model.source = source.cloned();
    Ok(next)
}

/// The warnings of sources that have changed (S27), as `check` and
/// `export` print them and the Export step shows them: one line a file,
/// `warning: model_source_changed: …`, in the order the project first
/// names each file. A program is always made from the model the project
/// holds, so a file that has changed and has not been taken is said, and
/// stops nothing. A file that is missing or cannot be read is no
/// warning: the project holds the model.
#[must_use]
pub fn source_lines(project: &Project, states: &[(ModelId, SourceState)]) -> Vec<String> {
    let changed = |model: &Model| {
        states
            .iter()
            .any(|(id, state)| *id == model.id && matches!(state, SourceState::Changed(_)))
    };
    let mut files: Vec<(&str, Vec<&str>)> = Vec::new();
    for model in &project.models {
        let Some(source) = model.source.as_ref().filter(|_| changed(model)) else {
            continue;
        };
        match files.iter_mut().find(|(path, _)| *path == source.path) {
            Some((_, names)) => names.push(&model.name),
            None => files.push((&source.path, vec![&model.name])),
        }
    }
    files
        .into_iter()
        .map(|(path, names)| {
            let (were, models) = if names.len() == 1 {
                ("was", "model")
            } else {
                ("were", "models")
            };
            format!(
                "warning: {SOURCE_CHANGED_CODE}: {path} has changed since {} {were} read from \
                 it. The program is made from the {models} in the project, not from the file: \
                 run `dreamcarve model update` to take the file's.",
                listed(&names)
            )
        })
        .collect()
}

/// `` `a` ``, `` `a` and `b` ``, `` `a`, `b` and `c` ``.
fn listed(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}
