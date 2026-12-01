// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model's file, read for a project (`docs/specs/phase-7/design.md`,
//! "Links"; functional spec, capability 136): its bytes, and what the
//! project records of it, the path relative to the project when the file
//! is beside or below it and the fingerprint of what was read. Both
//! binaries read a model through here, so both record the same source.
//! Noticing that a file has changed (slice 14) belongs here too.

use std::path::{Path, PathBuf};

use dc_job::model::{SourceFile, SourceStamp, source_path};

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

#[cfg(test)]
mod tests {
    use super::*;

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
