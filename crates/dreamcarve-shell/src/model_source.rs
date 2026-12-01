// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's file, read for a project (`docs/specs/phase-7/design.md`,
//! "Links"; functional spec, capability 136): its bytes, and what the
//! project records of it, the path relative to the project when the file
//! is beside or below it and the fingerprint of what was read. Both
//! binaries read a model through here, so both record the same source.
//!
//! Noticing that a file has changed is here too (capability 137):
//! [`stat`] is what a poll costs, [`read_recorded`] reads a recorded
//! file again with its fingerprint, and [`probe`] is the whole question
//! for a program with no session, the CLI: every source read once and
//! held to what its models record. The app polls with [`stat`] and
//! reads only what `dc_app::links::Links` asks for.

use std::path::{Path, PathBuf};

use dc_job::model::{FileStat, SourceFile, SourceStamp, SourceState, source_file, source_path};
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

/// What the file system says of `file` without reading it; `None` when
/// it is not there, or cannot be asked about.
#[must_use]
pub fn stat(file: &Path) -> Option<FileStat> {
    let found = std::fs::metadata(file).ok()?;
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
    /// The file is not there, or the project has no folder to look in.
    Missing,
    /// The file is there and could not be read.
    Unreadable(ShellError),
}

/// Reads the file a project in `project_dir` records as `recorded`
/// ([`dc_job::model::source_file`] says where it is).
#[must_use]
pub fn read_recorded(project_dir: Option<&Path>, recorded: &str) -> Reread {
    let Some(file) = source_file(project_dir, recorded) else {
        return Reread::Missing;
    };
    match read_capped(&file, MAX_FILE_BYTES) {
        Ok(bytes) => Reread::Read {
            stamp: SourceStamp::of(&bytes),
            file,
            bytes,
        },
        Err(ShellError::Read { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            Reread::Missing
        }
        Err(error) => Reread::Unreadable(error),
    }
}

/// The state of every model's source, in the project's order (models
/// with no file are left out): each file is read once, whole, and its
/// fingerprint held to what each of its models records. For a program
/// that keeps nothing between runs; whether the file reads as a model
/// is found when it is updated from.
#[must_use]
pub fn probe(project: &Project, project_dir: Option<&Path>) -> Vec<(ModelId, SourceState)> {
    // One read a file, however many bodies of it are models.
    let mut files: Vec<(&str, Result<Option<SourceStamp>, String>)> = Vec::new();
    let mut states = Vec::new();
    for model in &project.models {
        let Some(source) = &model.source else {
            continue;
        };
        let known = files.iter().position(|(path, _)| *path == source.path);
        let at = known.unwrap_or_else(|| {
            let found = match read_recorded(project_dir, &source.path) {
                Reread::Read { stamp, .. } => Ok(Some(stamp)),
                Reread::Missing => Ok(None),
                Reread::Unreadable(error) => Err(error.to_string()),
            };
            files.push((&source.path, found));
            files.len() - 1
        });
        let state = match files.get(at).map(|(_, found)| found) {
            Some(Ok(Some(stamp))) => SourceState::of(source, *stamp),
            Some(Ok(None)) | None => SourceState::Missing,
            Some(Err(reason)) => SourceState::Unreadable(reason.clone()),
        };
        states.push((model.id.clone(), state));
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
    /// listed. A stat says the length and is `None` for no file.
    #[test]
    fn a_source_is_the_same_changed_or_missing() {
        let dir = work_dir("probe");
        let file = dir.join("models").join("block.stl");
        let mut project = relief_project();
        let block = project.models[0].id.clone();

        assert_eq!(stat(&file), None);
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
        assert_eq!(stat(&file).map(|s| s.bytes), Some(5));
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

        // A folder where the file should be: there, and not readable.
        std::fs::remove_file(&file).expect("removed");
        std::fs::create_dir(&file).expect("a folder in its place");
        assert!(matches!(
            probe(&project, Some(&dir)).as_slice(),
            [(_, SourceState::Unreadable(_))]
        ));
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
}
