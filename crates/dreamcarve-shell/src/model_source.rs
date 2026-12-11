// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's file, read for a project (`docs/specs/phase-7/design.md`,
//! "Links"; functional spec, capability 136): its bytes, and what the
//! project records of it, the path relative to the project when the file
//! is beside or below it and the fingerprint of what was read. Both
//! binaries read a model through here, so both record the same source.
//!
//! Noticing that a file has changed is here too (capability 137):
//! [`stat_recorded`] is what a poll costs, [`read_recorded`] reads a
//! recorded file again with its fingerprint, and [`probe`] is the whole
//! question for a program with no session, the CLI: every source read
//! once and held to what its models record. The app polls with
//! [`stat_recorded`] and reads only what `dc_app::links::Links` asks
//! for.
//!
//! **What a project records is not trusted.** A project file can come
//! from anyone, and these three look at what it names without the user
//! asking. So each takes the recorded text, never a path, and goes
//! through one rule (`dc_job::model::locate`, decided from the text
//! before anything is touched): a network or device path is never
//! opened, and a relative path stays inside the project's folder. What
//! is left is opened only when it is a regular file, without waiting on
//! a pipe, and within the size limit. [`read`] is the other case: a
//! file the user named, which may be anywhere.

use std::path::{Path, PathBuf};

use dc_job::model::{
    FileStat, Located, NotFollowed, SourceFile, SourceStamp, SourceState, locate, source_path,
};
use dc_project::{ModelId, Project};

use crate::ShellError;
use crate::read::{MAX_FILE_BYTES, read_capped};

/// The path a project at `project_file` records for a model read from
/// `model_file` ([`dc_job::model::source_path`]): relative to the
/// project's folder, with `/`, when the file is in that folder or below
/// it, and absolute otherwise. Both paths are made absolute against the
/// working directory first; nothing has to exist, and links are not
/// followed.
#[must_use]
pub fn recorded_path(project_file: &Path, model_file: &Path) -> String {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    source_path(&absolute(project_file), &absolute(model_file))
}

/// Reads the model file `model_file` for the project at `project_file`:
/// its bytes, and the source the project records for them.
///
/// # Errors
///
/// [`ShellError::Read`] when the file cannot be read and
/// [`ShellError::FileTooLarge`] when it is past [`MAX_FILE_BYTES`].
pub fn read(project_file: &Path, model_file: &Path) -> Result<(Vec<u8>, SourceFile), ShellError> {
    let bytes = read_capped(model_file, MAX_FILE_BYTES)?;
    let source = SourceFile {
        path: recorded_path(project_file, model_file),
        stamp: SourceStamp::of(&bytes),
    };
    Ok((bytes, source))
}

/// The folder of the project at `project_file`, made absolute against
/// the working directory: where its relative sources are looked for.
#[must_use]
pub fn project_dir(project_file: &Path) -> PathBuf {
    let absolute =
        std::path::absolute(project_file).unwrap_or_else(|_| PathBuf::from(project_file));
    absolute
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// The file a recorded path may be followed to, by the one rule every
/// automatic look at a source goes through ([`stat_recorded`],
/// [`read_recorded`], [`probe`]): [`dc_job::model::locate`], which
/// decides from the text alone.
fn followed(project_dir: Option<&Path>, recorded: &str) -> Located {
    locate(project_dir, recorded)
}

/// What the file system says of the file a project in `project_dir`
/// records as `recorded`, without reading it: what a poll costs. `None`
/// when the path is not followed, when nothing is there, and when what
/// is there is not a regular file (a folder, a device, a pipe).
#[must_use]
pub fn stat_recorded(project_dir: Option<&Path>, recorded: &str) -> Option<FileStat> {
    let Located::File(file) = followed(project_dir, recorded) else {
        return None;
    };
    let found = std::fs::metadata(file)
        .ok()
        .filter(std::fs::Metadata::is_file)?;
    Some(FileStat {
        bytes: found.len(),
        modified: found.modified().ok(),
    })
}

/// A recorded source, read again.
#[derive(Debug)]
pub enum Reread {
    /// The file's bytes and their fingerprint.
    Read {
        /// Where the file is.
        file: PathBuf,
        /// What it holds.
        bytes: Vec<u8>,
        /// The fingerprint of that.
        stamp: SourceStamp,
    },
    /// No regular file is there, or the project has no folder to look
    /// in.
    Missing,
    /// The file is there and could not be read, or is too large.
    Unreadable(ShellError),
    /// The path is never opened unasked; nothing was touched.
    NotFollowed(NotFollowed),
}

/// `O_NONBLOCK`, so that opening a pipe put where a file was returns at
/// once instead of waiting for a writer. It changes nothing for a
/// regular file.
#[cfg(any(target_os = "linux", target_os = "android"))]
const OPEN_NONBLOCKING: i32 = 0o4000;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "dragonfly"
))]
const OPEN_NONBLOCKING: i32 = 0x0004;

/// Opens `file` for reading without waiting on what it turns out to be.
fn open_unwaiting(file: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "dragonfly"
    ))]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(OPEN_NONBLOCKING);
    }
    options.open(file)
}

/// The bytes of `file` when it is a regular file of at most
/// `limit_bytes`; `None` when nothing is there or what is there is not
/// a regular file. Nothing but a regular file is read: the kind is
/// checked before the file is opened, and again on the open handle, so
/// something put in its place between the two is not read either. The
/// size is checked before reading and enforced while reading, since a
/// file can grow.
fn read_regular(file: &Path, limit_bytes: u64) -> Result<Option<Vec<u8>>, ShellError> {
    use std::io::Read as _;
    let fail = |source: std::io::Error| ShellError::Read {
        path: file.to_path_buf(),
        source,
    };
    let too_large = |size_bytes: u64| ShellError::FileTooLarge {
        path: file.to_path_buf(),
        size_bytes,
        limit_bytes,
    };
    let absent = |error: &std::io::Error| error.kind() == std::io::ErrorKind::NotFound;
    let before = match std::fs::metadata(file) {
        Ok(found) => found,
        Err(error) if absent(&error) => return Ok(None),
        Err(error) => return Err(fail(error)),
    };
    if !before.is_file() {
        return Ok(None);
    }
    if before.len() > limit_bytes {
        return Err(too_large(before.len()));
    }
    let opened = match open_unwaiting(file) {
        Ok(opened) => opened,
        Err(error) if absent(&error) => return Ok(None),
        Err(error) => return Err(fail(error)),
    };
    let now = opened.metadata().map_err(fail)?;
    if !now.is_file() {
        return Ok(None);
    }
    if now.len() > limit_bytes {
        return Err(too_large(now.len()));
    }
    let mut bytes = Vec::with_capacity(usize::try_from(now.len()).unwrap_or(0));
    let read = opened
        .take(limit_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(fail)?;
    match u64::try_from(read) {
        Ok(read) if read <= limit_bytes => Ok(Some(bytes)),
        Ok(read) => Err(too_large(read)),
        Err(_) => Err(too_large(u64::MAX)),
    }
}

/// Reads the file a project in `project_dir` records as `recorded`,
/// when it may be followed there and is a regular file of at most
/// [`MAX_FILE_BYTES`].
#[must_use]
pub fn read_recorded(project_dir: Option<&Path>, recorded: &str) -> Reread {
    let file = match followed(project_dir, recorded) {
        Located::File(file) => file,
        Located::NoFolder => return Reread::Missing,
        Located::NotFollowed(why) => return Reread::NotFollowed(why),
    };
    match read_regular(&file, MAX_FILE_BYTES) {
        Ok(Some(bytes)) => Reread::Read {
            stamp: SourceStamp::of(&bytes),
            file,
            bytes,
        },
        Ok(None) => Reread::Missing,
        Err(error) => Reread::Unreadable(error),
    }
}

/// The state of every model's source, in the project's order (models
/// with no file are left out): each file is read once, whole, and its
/// fingerprint held to what each of its models records. For a program
/// that keeps nothing between runs; whether the file reads as a model
/// is found when it is updated from. A path that is not followed is
/// reported as that and nothing is opened.
#[must_use]
pub fn probe(project: &Project, project_dir: Option<&Path>) -> Vec<(ModelId, SourceState)> {
    // One read a file, however many bodies of it are models.
    let mut files: Vec<(&str, SourceState)> = Vec::new();
    let mut states = Vec::new();
    for model in &project.models {
        // A contour heightmap of one file a region has several: the
        // first that is not the same says how the model stands.
        let sources = dc_job::model::sources_of(model);
        if sources.is_empty() {
            continue;
        }
        let mut model_state: Option<SourceState> = None;
        for source in sources {
            let known = files.iter().position(|(path, _)| *path == source.path);
            let at = known.unwrap_or_else(|| {
                // `Changed` stands for "read, with this fingerprint" here;
                // each model holds it to its own record below.
                let found = match read_recorded(project_dir, &source.path) {
                    Reread::Read { stamp, .. } => SourceState::Changed(stamp),
                    Reread::Missing => SourceState::Missing,
                    Reread::Unreadable(error) => SourceState::Unreadable(error.to_string()),
                    Reread::NotFollowed(why) => SourceState::NotFollowed(why),
                };
                files.push((&source.path, found));
                files.len() - 1
            });
            let state = match files.get(at).map(|(_, found)| found) {
                Some(SourceState::Changed(stamp)) => SourceState::of(source, *stamp),
                Some(other) => other.clone(),
                None => SourceState::Missing,
            };
            if model_state.is_none() || model_state == Some(SourceState::Same) {
                model_state = Some(state);
            }
        }
        if let Some(state) = model_state {
            states.push((model.id.clone(), state));
        }
    }
    states
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::panic,
        clippy::expect_used,
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "test code reports failure by panicking"
    )]

    use dc_project::test_support::relief_project;

    use super::*;

    /// A fresh folder for the test `name`.
    fn work_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dreamcarve-shell-{name}-{}", std::process::id()));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).expect("old folder removed");
        }
        std::fs::create_dir_all(dir.join("models")).expect("folder made");
        dir
    }

    /// Acceptance 169: the relief's block records `models/block.stl`.
    /// With the file gone it is missing; holding the bytes the model
    /// records it is the same; holding others it has changed, with the
    /// fingerprint of what it holds; and a model with no file is not
    /// listed. A stat says the length and is `None` for no file. A
    /// folder at the recorded path is not a file: missing.
    #[test]
    fn a_source_is_the_same_changed_or_missing() {
        let dir = work_dir("probe");
        let file = dir.join("models").join("block.stl");
        let mut project = relief_project();
        let block = project.models[0].id.clone();

        assert_eq!(stat_recorded(Some(&dir), "models/block.stl"), None);
        assert_eq!(
            probe(&project, Some(&dir)),
            [(block.clone(), SourceState::Missing)]
        );
        assert!(matches!(
            read_recorded(Some(&dir), "models/block.stl"),
            Reread::Missing
        ));
        assert!(matches!(
            read_recorded(None, "models/block.stl"),
            Reread::Missing
        ));

        std::fs::write(&file, b"first").expect("written");
        let first = SourceStamp::of(b"first");
        let source = project.models[0].source.as_mut().unwrap();
        source.bytes = first.bytes;
        source.fnv1a_64 = first.hex();
        assert_eq!(
            stat_recorded(Some(&dir), "models/block.stl").map(|s| s.bytes),
            Some(5)
        );
        assert_eq!(
            probe(&project, Some(&dir)),
            [(block.clone(), SourceState::Same)]
        );

        // The same length, other bytes: the fingerprint tells.
        std::fs::write(&file, b"again").expect("written");
        assert_eq!(
            probe(&project, Some(&dir)),
            [(
                block.clone(),
                SourceState::Changed(SourceStamp::of(b"again"))
            )]
        );
        match read_recorded(Some(&dir), "models/block.stl") {
            Reread::Read {
                file: read,
                bytes,
                stamp,
            } => {
                assert_eq!(read, file);
                assert_eq!(bytes, b"again");
                assert_eq!(stamp, SourceStamp::of(b"again"));
            }
            other => panic!("expected the file, got {other:?}"),
        }

        // A folder where the file should be is not a file: missing.
        std::fs::remove_file(&file).expect("removed");
        std::fs::create_dir(&file).expect("a folder in its place");
        assert_eq!(stat_recorded(Some(&dir), "models/block.stl"), None);
        assert_eq!(
            probe(&project, Some(&dir)),
            [(block.clone(), SourceState::Missing)]
        );
        assert_eq!(
            project_dir(&dir.join("relief.dcv")),
            std::path::absolute(&dir).unwrap()
        );
        std::fs::remove_dir_all(&dir).expect("folder removed");
    }

    /// Capability 136: beside or below the project the path is relative,
    /// with `/` on every system; anywhere else it is absolute, so the
    /// file is found again wherever the program is started from.
    #[test]
    fn a_file_below_the_project_is_recorded_relative_to_it() {
        let job = Path::new("job");
        let project = job.join("plaque.dcv");
        assert_eq!(recorded_path(&project, &job.join("cube.stl")), "cube.stl");
        assert_eq!(
            recorded_path(&project, &job.join("models").join("cube.stl")),
            "models/cube.stl"
        );
        assert_eq!(
            recorded_path(Path::new("plaque.dcv"), Path::new("cube.stl")),
            "cube.stl"
        );
        let outside = recorded_path(&project, Path::new("cube.stl"));
        assert!(
            Path::new(&outside).is_absolute(),
            "{outside} is not absolute"
        );
        assert!(outside.ends_with("cube.stl"), "{outside}");
    }

    /// The security rule of "Algorithms → Links". A recorded network
    /// path, device path or path out of the project's folder is never
    /// touched: each is reported as not followed, by a stat, a read and
    /// a probe alike. The folder given here does not exist, and the
    /// escaping path names a file that does: were either looked at, the
    /// answers would be `Missing` and the file.
    #[test]
    fn a_network_a_device_and_an_escaping_path_are_never_opened() {
        let dir = work_dir("refused");
        std::fs::write(dir.join("secret.stl"), b"outside").expect("written");
        let inside = dir.join("models");
        for (recorded, why) in [
            (r"\\fileserver\share\block.stl", NotFollowed::Network),
            ("//fileserver/share/block.stl", NotFollowed::Network),
            (r"\\.\COM1", NotFollowed::Device),
            (r"\\?\C:\block.stl", NotFollowed::Device),
            ("../secret.stl", NotFollowed::Outside),
            ("sub/../../secret.stl", NotFollowed::Outside),
        ] {
            let mut project = relief_project();
            project.models[0].source.as_mut().unwrap().path = recorded.to_owned();
            let block = project.models[0].id.clone();
            assert_eq!(stat_recorded(Some(&inside), recorded), None, "{recorded}");
            assert!(
                matches!(read_recorded(Some(&inside), recorded), Reread::NotFollowed(w) if w == why),
                "{recorded}"
            );
            assert_eq!(
                probe(&project, Some(&inside)),
                [(block, SourceState::NotFollowed(why))],
                "{recorded}"
            );
        }
        std::fs::remove_dir_all(&dir).expect("folder removed");
    }

    /// An absolute local path is followed (a file that is not beside
    /// the project is recorded so), but only to a regular file within
    /// the size limit: a file over it is refused from its length before
    /// a byte is read, and a folder is not a file.
    #[test]
    fn an_absolute_path_is_followed_to_a_regular_file_within_the_limit() {
        let dir = work_dir("absolute");
        let file = std::path::absolute(dir.join("block.stl")).unwrap();
        std::fs::write(&file, b"twelve bytes").expect("written");
        let recorded = file.to_string_lossy().into_owned();
        assert_eq!(stat_recorded(None, &recorded).map(|s| s.bytes), Some(12));
        match read_recorded(None, &recorded) {
            Reread::Read { bytes, stamp, .. } => {
                assert_eq!(bytes, b"twelve bytes");
                assert_eq!(stamp, SourceStamp::of(b"twelve bytes"));
            }
            other => panic!("expected the file, got {other:?}"),
        }
        assert_eq!(
            read_regular(&file, 12).expect("within the limit"),
            Some(b"twelve bytes".to_vec())
        );
        match read_regular(&file, 11) {
            Err(ShellError::FileTooLarge {
                size_bytes,
                limit_bytes,
                ..
            }) => assert_eq!((size_bytes, limit_bytes), (12, 11)),
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert_eq!(read_regular(&dir, 100).expect("a folder"), None);
        assert_eq!(
            read_regular(&dir.join("none.stl"), 100).expect("nothing"),
            None
        );
        std::fs::remove_dir_all(&dir).expect("folder removed");
    }

    /// A pipe at the recorded path is not a file: it is missing, at
    /// once. With no writer, reading it the ordinary way would wait for
    /// ever, and this test with it. The open itself does not wait
    /// either, which is what covers a pipe put there between the check
    /// and the open.
    #[cfg(unix)]
    #[test]
    fn a_pipe_at_the_recorded_path_is_missing_and_never_waited_on() {
        let dir = work_dir("pipe");
        let pipe = dir.join("models").join("block.stl");
        let made = std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .expect("mkfifo runs");
        assert!(made.success());
        assert_eq!(stat_recorded(Some(&dir), "models/block.stl"), None);
        assert!(matches!(
            read_recorded(Some(&dir), "models/block.stl"),
            Reread::Missing
        ));
        assert_eq!(read_regular(&pipe, 100).expect("a pipe"), None);
        let opened = open_unwaiting(&pipe).expect("opens without a writer");
        assert!(!opened.metadata().unwrap().is_file());
        let project = relief_project();
        assert_eq!(
            probe(&project, Some(&dir)),
            [(project.models[0].id.clone(), SourceState::Missing)]
        );
        std::fs::remove_dir_all(&dir).expect("folder removed");
    }
}
