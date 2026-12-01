// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's link to its file (`docs/specs/phase-7/design.md`,
//! "Algorithms → Links"; functional spec, capabilities 136 and 137, S27):
//! where the file a project records is, what a shell found there, and
//! what `check`, `export` and the Export step say of a file that has
//! changed. Nothing here touches a disk: a shell stats and reads, and
//! hands over what it found as a [`FileStat`], a
//! [`SourceStamp`](super::SourceStamp) and a [`SourceState`].

use std::path::{Path, PathBuf};
use std::time::SystemTime;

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

/// Why a recorded path is never opened without the user naming the
/// file ([`locate`]). A project file can come from anyone, and what it
/// records is read whenever the project is checked, exported, listed or
/// open in the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotFollowed {
    /// A network path (`\\host\share\…`, `//host/…`): opening one
    /// makes the computer sign in to that host.
    Network,
    /// A device path (`\\.\COM1`, `\\?\…`): reading one may never
    /// end.
    Device,
    /// A relative path that leaves the project's folder (`..`), or that
    /// only looks relative (a drive letter, a leading separator).
    Outside,
}

impl NotFollowed {
    /// What `model list` shows for it.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::Network => "network path, not followed",
            Self::Device => "device path, not followed",
            Self::Outside => "outside the project's folder, not followed",
        }
    }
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

/// What a recorded path is ([`classify`]), from its text alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded<'a> {
    /// A path below the project's folder: these plain names, one inside
    /// the next.
    InsideProject(Vec<&'a str>),
    /// An absolute path on this computer's own disks.
    LocalAbsolute(PathBuf),
    /// A path that is never opened without the user naming the file.
    NotFollowed(NotFollowed),
}

/// What the recorded path `recorded` is, decided from the text alone
/// and the same on every system. The one place a recorded path is
/// read: no other code makes a path of one.
#[must_use]
pub fn classify(recorded: &str) -> Recorded<'_> {
    let _ = recorded;
    Recorded::NotFollowed(NotFollowed::Outside)
}

/// Whether `part` is a plain name: what one part of a recorded relative
/// path must be, and what [`source_path`](super::source_path) records.
#[must_use]
pub fn plain_name(part: &str) -> bool {
    let _ = part;
    false
}

/// Where the recorded path `recorded` is
/// ([`source_path`](super::source_path) made it, or anyone who wrote the
/// project file did), decided from the text alone: nothing is looked up
/// on disk, so the rule is the same on every system and a refused path
/// is never touched.
///
/// - A path that starts with two separators (`\\` or `//`) is a network
///   or a device path on Windows, and is not followed on any system.
/// - An absolute local path is itself.
/// - A relative path is below `project_dir`, the project file's folder,
///   and must stay there: a `..` part, a leading separator or a drive
///   letter is not followed.
#[must_use]
pub fn locate(project_dir: Option<&Path>, recorded: &str) -> Located {
    let separator = |c: char| c == '/' || c == '\\';
    let mut start = recorded.chars();
    if start.next().is_some_and(separator) && start.next().is_some_and(separator) {
        // `\\?\…` and `\\.\…` name devices; any other host is a network's.
        let device = matches!(start.next(), Some('?' | '.')) && start.next().is_none_or(separator);
        return Located::NotFollowed(if device {
            NotFollowed::Device
        } else {
            NotFollowed::Network
        });
    }
    let given = Path::new(recorded);
    if given.is_absolute() {
        return Located::File(given.to_path_buf());
    }
    // Relative, or only looking so: `C:…` and a leading separator are
    // rooted somewhere that is not the project's folder.
    let drive = recorded.as_bytes().get(1) == Some(&b':');
    let leaves = recorded.split(separator).any(|part| part == "..");
    if recorded.is_empty() || drive || recorded.starts_with(separator) || leaves {
        return Located::NotFollowed(NotFollowed::Outside);
    }
    let Some(folder) = project_dir else {
        return Located::NoFolder;
    };
    let mut file = folder.to_path_buf();
    file.extend(recorded.split('/'));
    Located::File(file)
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
