// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the path a model records for its file is, from its text alone
//! (`docs/specs/phase-7/design.md`, "Algorithms → Links", "A recorded
//! path is not trusted"; functional spec, capability 137). A project
//! file can come from anyone, and what it records is looked at whenever
//! the project is checked, exported, listed or open in the app, so one
//! classifier decides, the same on every system and before anything
//! touches a disk, which paths are ever followed. `dc_job::model::locate`
//! is the only code that makes a path of what [`classify`] allows, and
//! validation warns of a path it refuses
//! ([`crate::Problem::ModelSourceNotFollowed`]).

use std::path::PathBuf;

/// Why a recorded path is never opened without the user naming the
/// file (`dc_job::model::locate`). A project file can come from anyone, and what it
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
    /// What the path is, as a sentence names it: validation's warning
    /// and the app's *not followed* line.
    #[must_use]
    pub const fn what(self) -> &'static str {
        match self {
            Self::Network => "a network path",
            Self::Device => "a device path",
            Self::Outside => "a path that leaves the project's folder",
        }
    }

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

/// Either separator: a project written on one system is read on
/// another, and Windows takes both.
fn is_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

/// The names Windows gives its devices in every folder, with or without
/// an extension: opening `sub/NUL.stl` there opens the device.
const DEVICE_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Whether `part` is a plain name: what one part of a recorded relative
/// path must be, and what `dc_job::model::source_path` records.
/// Not empty, not `.` or `..`; no separator, no colon (a drive, an
/// alternate stream) and no control character; not ending in a dot or a
/// space, which Windows drops (so `.. ` would be `..`); and not a
/// device name of Windows.
#[must_use]
pub fn plain_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end_matches(' ');
    !(part.is_empty()
        || part == "."
        || part == ".."
        || part.ends_with(['.', ' '])
        || part
            .chars()
            .any(|c| is_separator(c) || c == ':' || c.is_control())
        || DEVICE_NAMES
            .iter()
            .any(|device| device.eq_ignore_ascii_case(stem)))
}

/// What the recorded path `recorded` is, decided from the text alone
/// and the same on every system. The one place a recorded path is
/// read: no other code makes a path of one.
///
/// - Two separators at the start: a network path, or a device
///   (`\\?\…`, `\\.\…`). Never followed.
/// - One `/` at the start, or a drive with a root (`C:\…`, `C:/…`): an
///   absolute local path.
/// - Anything else is relative, split at either separator, and every
///   part must be a [`plain_name`]; otherwise it is not followed. So no
///   part that would climb out (`..`), restart the path (`C:\x`,
///   `\\host\share` after a `/`) or name a device gets any further.
#[must_use]
pub fn classify(recorded: &str) -> Recorded<'_> {
    let mut start = recorded.chars();
    let (first, second, third, fourth) = (start.next(), start.next(), start.next(), start.next());
    if first.is_some_and(is_separator) && second.is_some_and(is_separator) {
        let device = matches!(third, Some('?' | '.')) && fourth.is_none_or(is_separator);
        return Recorded::NotFollowed(if device {
            NotFollowed::Device
        } else {
            NotFollowed::Network
        });
    }
    let rooted_drive = first.is_some_and(|c| c.is_ascii_alphabetic())
        && second == Some(':')
        && third.is_some_and(is_separator);
    if first == Some('/') || rooted_drive {
        return Recorded::LocalAbsolute(PathBuf::from(recorded));
    }
    let parts: Vec<&str> = recorded.split(is_separator).collect();
    if parts.iter().all(|part| plain_name(part)) {
        Recorded::InsideProject(parts)
    } else {
        Recorded::NotFollowed(NotFollowed::Outside)
    }
}
