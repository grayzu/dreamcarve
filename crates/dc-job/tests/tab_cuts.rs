// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! No cut goes into a tab (`docs/specs/phase-7/twins-and-through.md`,
//! capability 276, S39, acceptance 278; slice 70), on every committed
//! project that has tabs: the check the emitter makes of every program
//! refuses none of them, on its own post-processor, and the quick-start,
//! golden and tab-corpus projects on each of the six bundled ones. That
//! the programs are unchanged is the golden and digest tests' (the check
//! writes nothing; it only refuses).

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::{Path, PathBuf};

use dc_job::ProgramSplit;
use dc_project::{Operation, PostProcessorRef, Project};

use common::{DATE, checked_projects, repo_root};

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

/// Every `.dcv` file under `dir`, but in build output, hidden
/// directories and the book's built pages.
fn dcv_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            let built_book = path.ends_with("docs/book/book");
            if !built_book && name != "target" && !name.starts_with('.') {
                dcv_files(&path, found);
            }
        } else if path.extension().is_some_and(|e| e == "dcv") {
            found.push(path);
        }
    }
}

/// Whether `project` has a tab of any kind: placed, a model's or a
/// drawn shape's, or a Profile's request.
fn has_tabs(project: &Project) -> bool {
    !project.tabs.is_empty()
        || !project.model_tabs.is_empty()
        || project
            .operations
            .iter()
            .any(|op| matches!(op, Operation::Profile(p) if p.tabs.is_some()))
}

/// Acceptance 278: every committed project with tabs that loads builds
/// with no cut into a tab: on its own post-processor, and the checked
/// projects on all six.
#[test]
fn every_committed_project_with_tabs_keeps_them() {
    let mut files = Vec::new();
    dcv_files(&repo_root(), &mut files);
    files.sort();
    let six: Vec<PathBuf> = checked_projects()
        .into_iter()
        .filter_map(|(_, path)| path.canonicalize().ok())
        .collect();
    let mut checked = 0;
    for path in files {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        // Fixtures of refused files are refused before any program.
        let Ok(loaded) = dc_project::load(&bytes) else {
            continue;
        };
        let project = loaded.project;
        if !has_tabs(&project) {
            continue;
        }
        checked += 1;
        let posts: Vec<Option<&str>> = if path.canonicalize().is_ok_and(|p| six.contains(&p)) {
            POSTS.iter().copied().map(Some).collect()
        } else {
            vec![None]
        };
        for post in posts {
            let mut on = project.clone();
            if let Some(post) = post {
                on.post_processor = PostProcessorRef::latest(post).expect("bundled");
            }
            let built = dc_job::build(&on, ProgramSplit::ProjectDefault, DATE);
            let into: Vec<_> = built
                .findings
                .errors
                .iter()
                .filter(|e| e.message.contains("into tab"))
                .collect();
            assert!(into.is_empty(), "{}, {post:?}: {into:?}", path.display());
        }
    }
    assert!(checked >= 20, "{checked} committed projects with tabs");
}
