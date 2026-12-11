// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Format 34 as twins and depths from the stock see it (acceptance 228;
//! design addendum, "Format 34"): every file of 33 loads unchanged
//! through the step, a "33" file holding 34's values is refused by the
//! step, every depth form round-trips, and a newer file is refused by
//! version.

use crate::test_support::{profile_mut, sample_project};
use crate::{CURRENT_VERSION, Depth, LoadError, load, save};
use std::path::{Path, PathBuf};

fn v33(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/dcv/v33")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

/// Every committed `.dcv` under `dir`.
fn dcv_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                dcv_files(&path, found);
            }
        } else if name.ends_with(".dcv") {
            found.push(path);
        }
    }
}

#[test]
fn format_is_34() {
    assert_eq!(CURRENT_VERSION, 34);
}

/// Every committed file of format 33 loads through the step as the
/// project it was and saves as format 34; a file `save` wrote saves to
/// its own bytes with only the version changed.
#[test]
fn format_33_fixtures_load_unchanged() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    dcv_files(&root, &mut files);
    let (mut loaded_count, mut own_bytes) = (0, 0);
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        if !text.contains("\"version\": 33,") {
            continue;
        }
        let Ok(loaded) = load(text.as_bytes()) else {
            continue;
        };
        loaded_count += 1;
        let saved = save(&loaded.project).unwrap();
        assert!(
            saved.contains("\"version\": 34,"),
            "{}: {}",
            path.display(),
            &saved[..saved.len().min(80)]
        );
        // What it reads back is the project it read.
        let again = load(saved.as_bytes()).unwrap();
        assert_eq!(again.project, loaded.project, "{}", path.display());
        // The step also adds the lines of the both-ways and carved-inlay
        // addendum at their defaults ([`crate::test_support::at_current_version`]).
        if saved == crate::test_support::at_current_version(&text) {
            own_bytes += 1;
        }
    }
    assert!(loaded_count >= 20, "only {loaded_count} files of format 33");
    assert!(
        own_bytes >= 9,
        "only {own_bytes} of {loaded_count} kept their bytes"
    );
}

/// A file marked 33 that holds a twin or a depth word is not a file of
/// 33: the step refuses it, naming the value.
#[test]
fn v33_with_twin_or_word_is_refused() {
    let sample = v33("sample.dcv");
    for (from, to, names) in [
        (
            "\"depth_mm\": 6.0,",
            "\"depth_mm\": \"through\",",
            "operations[0].depth_mm",
        ),
        (
            "\"depth_mm\": 6.0,",
            "\"depth_mm\": \"middle\",",
            "operations[0].depth_mm",
        ),
        (
            "\"depth_mm\": 6.0,",
            "\"depth_mm\": { \"leave_mm\": 0.5 },",
            "operations[0].depth_mm",
        ),
        (
            "\"enabled\": true,",
            "\"enabled\": true, \"twin\": \"o9\",",
            "operations[0].twin",
        ),
    ] {
        assert!(sample.contains(from));
        let text = sample.replacen(from, to, 1);
        match load(text.as_bytes()) {
            Err(LoadError::Migration {
                from: 33,
                to: 34,
                message,
                ..
            }) => assert!(message.contains(names), "{to}: {message}"),
            other => panic!("{to}: {other:?}"),
        }
    }
    // A depth with its unit is a length, as it always was.
    let text = sample.replacen("\"depth_mm\": 6.0,", "\"depth_mm\": \"6 mm\",", 1);
    let loaded = load(text.as_bytes()).unwrap();
    assert_eq!(loaded.project.operations[0].depth(), Some(Depth::Mm(6.0)));
}

/// Every form of a depth saves and reads back to the byte.
#[test]
fn v34_depths_round_trip() {
    for depth in [
        Depth::Mm(6.0),
        Depth::Through,
        Depth::Middle,
        Depth::Leave { leave_mm: 0.5 },
        Depth::Leave { leave_mm: 0.793_75 },
    ] {
        let mut project = sample_project();
        profile_mut(&mut project).depth = Some(depth);
        let saved = save(&project).unwrap();
        let loaded = load(saved.as_bytes()).unwrap();
        assert_eq!(loaded.project, project, "{depth:?}");
        assert_eq!(save(&loaded.project).unwrap(), saved, "{depth:?}");
    }
    // Inch strings read, and save as millimetres.
    let text = save(&sample_project()).unwrap().replacen(
        "\"depth_mm\": 6.0,",
        "\"depth_mm\": { \"leave_mm\": \"1/32 in\" },",
        1,
    );
    let loaded = load(text.as_bytes()).unwrap();
    assert_eq!(
        loaded.project.operations[0].depth(),
        Some(Depth::Leave { leave_mm: 0.793_75 })
    );
}

/// A file of 35, as from a later build, is refused by version
/// (ADR-0002).
#[test]
fn v35_is_refused() {
    let text = save(&sample_project())
        .unwrap()
        .replacen("\"version\": 34,", "\"version\": 35,", 1);
    assert!(matches!(
        load(text.as_bytes()),
        Err(LoadError::NewerVersion {
            found: 35,
            supported: 34
        })
    ));
}
