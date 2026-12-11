// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of the sides in the project file
//! (`docs/specs/phase-7/two-sided-design.md`, "Test plan → Format (slice
//! 23)"): what a two-sided project saves, and that a project with one
//! side saves the bytes it saved before sides existed.

#![allow(clippy::unwrap_used, clippy::panic, reason = "tests fail by panicking")]

use super::*;
use crate::model::{Operation, PlacedTab, Project};
use crate::test_support::{
    drawing_project, photo_project, relief_project, sample_bore, sample_drill, sample_engrave,
    sample_inlay, sample_photo_v_carve, sample_pocket, sample_project, sample_surface_finish,
    sample_surface_rough, sample_tab, sample_v_carve, two_sided_project,
};
use crate::{load, save, validate};
use std::path::{Path, PathBuf};

mod mirror;

/// The keys this sub-phase adds to a file, each as a file writes it. A
/// polygon's `"sides": 6` is a shape's and is not one of them.
const NEW_KEYS: [&str; 6] = [
    "\"face\":",
    "\"sides\": {",
    "\"sides\": \"",
    "\"model_tabs\":",
    "\"past_edge_mm\":",
    "\"seen_from\":",
];

/// The new keys `text` holds.
fn new_keys_in(text: &str) -> Vec<&'static str> {
    NEW_KEYS
        .into_iter()
        .filter(|key| text.contains(key))
        .collect()
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn v33(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/dcv/v33")
        .join(name)
}

/// Every committed `.dcv` under `dir`, by walking it: `target` and the
/// folders whose names start with a dot are not the repository's.
fn dcv_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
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

/// One operation of every kind, on the top side.
fn every_kind() -> Vec<Operation> {
    let mut operations = sample_project().operations;
    operations.extend([
        Operation::Pocket(sample_pocket()),
        Operation::Drill(sample_drill()),
        Operation::Bore(sample_bore()),
        Operation::Engrave(sample_engrave()),
        Operation::VCarve(sample_v_carve()),
        Operation::Inlay(sample_inlay()),
        Operation::PhotoVCarve(sample_photo_v_carve()),
        Operation::SurfaceRough(sample_surface_rough()),
        Operation::SurfaceFinish(sample_surface_finish()),
    ]);
    operations
}

/// Acceptance 195, capability 169: a project with one side saves none of
/// the new keys, whatever it holds (a plain profile, a drawing, a
/// picture, two models with their surface operations), and a project
/// switched to two sides and back saves the bytes it saved before.
#[test]
fn a_one_sided_project_saves_nothing_new() {
    for (name, project) in [
        ("sample", sample_project()),
        ("drawing", drawing_project()),
        ("photo", photo_project()),
        ("relief", relief_project()),
    ] {
        let before = save(&project).unwrap();
        assert_eq!(new_keys_in(&before), Vec::<&str>::new(), "{name}");

        let mut two = project.clone();
        two.stock.sides = Sides::Two {
            flip: Flip::FrontToBack,
        };
        assert_ne!(save(&two).unwrap(), before, "{name}: two sides are saved");
        two.stock.sides = Sides::One;
        assert_eq!(save(&two).unwrap(), before, "{name}: and back");
    }
}

/// A two-sided project with everything a side adds (both flips, a
/// bottom-side operation of every kind, a bottom-side tab, model tabs, a
/// *Past the edge line* each way) loads as the project it was, and its
/// file says each thing in the words the design gives.
#[test]
fn two_sides_round_trip() {
    for (flip, word) in [
        (Flip::LeftToRight, "left_to_right"),
        (Flip::FrontToBack, "front_to_back"),
    ] {
        let mut project = two_sided_project();
        project.stock.sides = Sides::Two { flip };
        project.bitmaps = photo_project().bitmaps;
        project
            .operations
            .extend(every_kind().into_iter().enumerate().map(|(k, op)| {
                match op.with_face(Face::Bottom) {
                    Operation::SurfaceRough(mut rough) => {
                        rough.id = crate::OperationId::new(format!("b{k}"));
                        rough.past_edge_mm = -1.5;
                        Operation::SurfaceRough(rough)
                    }
                    other => other,
                }
            }));
        project.tabs = vec![
            sample_tab("tab8", 25.0, 0.0),
            PlacedTab {
                face: Face::Bottom,
                ..sample_tab("tab9", 0.0, 15.0)
            },
        ];
        let text = save(&project).unwrap();
        let loaded = load(text.as_bytes()).unwrap();
        assert_eq!(loaded.project, project, "{word}");
        assert_eq!(save(&loaded.project).unwrap(), text, "{word}");
        assert!(
            text.contains(&format!(
                "    \"sides\": {{\n      \"two\": {{\n        \"flip\": \"{word}\"\n      }}\n    }}\n"
            )),
            "{word}: {text}"
        );
        for key in [
            "\"face\": \"bottom\"",
            "\"past_edge_mm\": 1.0",
            "\"past_edge_mm\": -1.5",
            "\n  \"model_tabs\": [\n",
            "\"thickness_mm\": 6.0",
        ] {
            assert!(text.contains(key), "{word}: no {key}");
        }
        assert!(!text.contains("\"face\": \"top\""), "{word}");
        assert!(!text.contains("seen_from"), "{word}");
    }
}

/// The sides are an enum with a unit variant, so one side may also be
/// written out as the plain string `"one"`; a key the turn does not have
/// is refused, as every unknown key is.
#[test]
fn one_side_may_be_written_out_and_a_stray_key_is_refused() {
    let text = save(&sample_project()).unwrap();
    let thickness = "    \"thickness_mm\": 6.0\n";
    assert!(text.contains(thickness));

    let written = text.replace(
        thickness,
        "    \"thickness_mm\": 6.0,\n    \"sides\": \"one\"\n",
    );
    let loaded = load(written.as_bytes()).unwrap();
    assert_eq!(loaded.project, sample_project());
    assert_eq!(save(&loaded.project).unwrap(), text, "and is not saved");

    let stray = text.replace(
        thickness,
        "    \"thickness_mm\": 6.0,\n    \"sides\": { \"two\": { \"flip\": \"left_to_right\", \"axis\": \"x\" } }\n",
    );
    let err = load(stray.as_bytes()).unwrap_err();
    assert!(err.to_string().contains("axis"), "{err}");

    let sideways = text.replace(
        thickness,
        "    \"thickness_mm\": 6.0,\n    \"sides\": { \"two\": { \"flip\": \"sideways\" } }\n",
    );
    let err = load(sideways.as_bytes()).unwrap_err();
    assert!(err.to_string().contains("sideways"), "{err}");
}

/// In a two-sided project an operation and a Profile's tab on the top
/// side save no side; on the bottom they save it where the design puts
/// it, after `enabled` and after `holds_slug`.
#[test]
fn a_top_operation_and_tab_save_no_side() {
    let mut project = sample_project();
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    project.tabs = vec![sample_tab("tab1", 25.0, 0.0)];
    let top = save(&project).unwrap();
    assert!(!top.contains("\"face\""), "{top}");

    project.operations = project
        .operations
        .into_iter()
        .map(|op| op.with_face(Face::Bottom))
        .collect();
    project.tabs[0].face = Face::Bottom;
    let bottom = save(&project).unwrap();
    assert!(
        bottom.contains("      \"enabled\": true,\n      \"face\": \"bottom\",\n"),
        "{bottom}"
    );
    assert!(
        bottom.contains("      \"holds_slug\": false,\n      \"face\": \"bottom\"\n"),
        "{bottom}"
    );
    assert_eq!(bottom.matches("\"face\"").count(), 2);
    assert_eq!(load(bottom.as_bytes()).unwrap().project, project);
}

/// `each_kind!`: every kind of operation has a side, which
/// [`Operation::with_face`] changes and nothing else (acceptance 195: an
/// operation moved to the other side keeps its settings).
#[test]
fn every_kind_has_a_face_and_keeps_its_settings_when_moved() {
    let operations = every_kind();
    assert_eq!(operations.len(), 10, "one of every kind");
    for op in operations {
        assert_eq!(op.face(), Face::Top, "{}", op.kind());
        let moved = op.clone().with_face(Face::Bottom);
        assert_eq!(moved.face(), Face::Bottom, "{}", op.kind());
        assert_ne!(moved, op, "{}", op.kind());
        assert_eq!(moved.with_face(Face::Top), op, "{}", op.kind());
        assert_eq!(
            op.past_edge_mm().is_some(),
            matches!(op, Operation::SurfaceRough(_) | Operation::SurfaceFinish(_)),
            "{}",
            op.kind()
        );
    }
}

/// The two sides' names, and that each is the other's other.
#[test]
fn a_face_names_itself_and_its_other() {
    assert_eq!(Face::default(), Face::Top);
    assert_eq!(Face::Top.as_str(), "top");
    assert_eq!(Face::Bottom.as_str(), "bottom");
    assert_eq!(Face::Top.other(), Face::Bottom);
    assert_eq!(Face::Bottom.other(), Face::Top);
    assert!(Face::Top.is_top() && !Face::Bottom.is_top());
    assert_eq!(Sides::default(), Sides::One);
    assert_eq!(Sides::One.flip(), None);
    let two = Sides::Two {
        flip: Flip::FrontToBack,
    };
    assert_eq!(two.flip(), Some(Flip::FrontToBack));
    assert!(two.is_two() && !two.is_one() && Sides::One.is_one());
    assert_eq!(Flip::LeftToRight.describe(), "left to right");
    assert_eq!(Flip::FrontToBack.describe(), "front to back");
}

/// Set this environment variable to rewrite `two-sided.dcv` from its
/// builder instead of comparing it; the test then fails so the run is
/// not mistaken for a check.
const UPDATE: &str = "DC_PROJECT_UPDATE_V33_FIXTURES";

/// The two-sided fixture (a six-cornered ball centred in the thickness,
/// four model tabs, a rough and a finish a side, four alignment holes
/// and their Drill) loads as the project it was, with nothing for
/// validation to say, and saves byte for byte.
#[test]
fn two_sided_v33_loads_and_saves_the_same() {
    let path = v33("two-sided.dcv");
    if std::env::var_os(UPDATE).is_some() {
        // The current version's; version 33's is kept as it was written.
        let current =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dcv/v34/two-sided.dcv");
        std::fs::write(&current, save(&two_sided_project()).unwrap()).unwrap();
        panic!("{UPDATE} is set: the fixture was rewritten, not checked");
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"version\": 33,"), "a version 33 file");
    let loaded = load(text.as_bytes()).unwrap();
    assert_eq!(loaded.project, two_sided_project());
    assert_eq!(loaded.problems, vec![]);
    assert_eq!(loaded.notes, vec![]);
    assert_eq!(save(&loaded.project).unwrap(), at_current(&text));
    assert_eq!(
        new_keys_in(&text),
        vec![
            "\"face\":",
            "\"sides\": {",
            "\"model_tabs\":",
            "\"past_edge_mm\":"
        ]
    );
    // A model in the file is seen from above, whatever side cuts it.
    assert!(
        loaded
            .project
            .models
            .iter()
            .all(|model| model.seen_from == Face::Top)
    );
}

/// The new lengths take a unit, as every length of the file does
/// (addendum A6): *Past the edge line*, and a model tab's width and
/// thickness.
#[test]
fn the_new_lengths_take_units() {
    let text = save(&two_sided_project()).unwrap();
    let with_units = text
        .replace("\"past_edge_mm\": 1.0", "\"past_edge_mm\": \"1/16 in\"")
        .replace("\"thickness_mm\": 6.0", "\"thickness_mm\": \"1/4 in\"")
        .replace("\"width_mm\": 6.0", "\"width_mm\": \"10 mm\"");
    assert_ne!(with_units, text);
    let project = load(with_units.as_bytes()).unwrap().project;
    let past: Vec<f64> = project
        .operations
        .iter()
        .filter_map(Operation::past_edge_mm)
        .collect();
    assert_eq!(past.len(), 4);
    for (k, expected) in [0.0, 1.5875, 0.0, 1.5875].into_iter().enumerate() {
        assert!((past[k] - expected).abs() < 1e-12, "{past:?}");
    }
    assert_eq!(project.model_tabs.len(), 4);
    for tab in &project.model_tabs {
        assert!((tab.thickness_mm - 6.35).abs() < 1e-12, "{tab:?}");
        assert!((tab.width_mm - 10.0).abs() < 1e-12, "{tab:?}");
    }
}

/// `relief.dcv`, format 33 as it was written before sides existed, is
/// untouched: it holds none of the new keys, loads as one side with
/// every operation on the top, and saves byte for byte.
#[test]
fn relief_v33_is_still_what_it_was() {
    let text = std::fs::read_to_string(v33("relief.dcv")).unwrap();
    assert_eq!(new_keys_in(&text), Vec::<&str>::new());
    let loaded = load(text.as_bytes()).unwrap();
    let project: &Project = &loaded.project;
    assert_eq!(project.stock.sides, Sides::One);
    assert!(project.model_tabs.is_empty());
    assert!(project.operations.iter().all(|op| op.face() == Face::Top));
    assert!(
        project
            .operations
            .iter()
            .all(|op| op.past_edge_mm().unwrap_or(0.0).abs() <= 0.0)
    );
    assert_eq!(validate(project), vec![]);
    assert_eq!(saved_as_33(&save(project).unwrap()), at_current(&text));
}

/// `saved`, as `save` writes a project now, without the lines format 34
/// gave its Profiles and carves (both-ways and carved-inlay design
/// addendum, "Data model"), to compare with a file written before.
fn saved_as_33(saved: &str) -> String {
    crate::test_support::without_format_34_lines(saved)
}

/// `text`, a file written at format 33, as `save` writes it now but for
/// the lines [`saved_as_33`] takes out: the step from 33 to 34 changes
/// the version line, and adds those (contour heightmap design addendum,
/// "Format 34"). Any other file as it is.
fn at_current(text: &str) -> String {
    text.replacen(
        "\"version\": 33,",
        &format!("\"version\": {},", crate::CURRENT_VERSION),
        1,
    )
}

/// Capability 169 over every project file the repository commits: the
/// fixtures of every format version, the golden corpus's, the CLI's and
/// the book's. Each that loads has one side, saves none of the new
/// keys, and saves the same bytes again once loaded from them; each
/// already at the current version and written by `save` saves the very
/// bytes it holds, the three fixtures of format 33 among them. The two-sided fixture and the
/// spoon quick start's project are the two files with two sides. Since a side's fields are the only change to what is written,
/// and each is absent at its default, a one-sided project's file is what
/// it was before them.
#[test]
fn every_committed_project_file_saves_what_it_saved() {
    let mut files = Vec::new();
    dcv_files(&repo_root(), &mut files);
    assert!(files.len() > 150, "found only {} files", files.len());
    let (mut loaded_count, mut current, mut same_bytes) = (0, 0, 0);
    for path in &files {
        let bytes = std::fs::read(path).unwrap();
        // Some fixtures are files that must not load.
        let Ok(loaded) = load(&bytes) else {
            continue;
        };
        loaded_count += 1;
        let saved = save(&loaded.project).unwrap();
        if path.ends_with("v33/two-sided.dcv") || path.ends_with("v34/two-sided.dcv") {
            assert!(loaded.project.stock.sides.is_two());
            continue;
        }
        // The spoon quick start's project, the test part: two sides,
        // written by `save`, so its own bytes.
        if path.ends_with("book/spoon.dcv") {
            assert!(loaded.project.stock.sides.is_two());
            assert_eq!(
                saved_as_33(&saved),
                saved_as_33(&at_current(&String::from_utf8_lossy(&bytes))),
                "{}",
                path.display()
            );
            continue;
        }
        assert_eq!(loaded.project.stock.sides, Sides::One, "{}", path.display());
        assert_eq!(
            new_keys_in(&saved),
            Vec::<&str>::new(),
            "{}",
            path.display()
        );
        let again = load(saved.as_bytes()).unwrap();
        assert_eq!(save(&again.project).unwrap(), saved, "{}", path.display());
        let text = at_current(&String::from_utf8_lossy(&bytes));
        if text.contains(&format!("\"version\": {},", crate::CURRENT_VERSION)) {
            // A file of the current version is one `save` wrote: it is
            // its own bytes.
            current += 1;
            // A file `save` wrote is its own bytes. Thirteen of the
            // golden corpus's and the CLI's are laid out by hand or by
            // another writer (a list on one line, a vertex on four) and
            // are not; those are held to the rest of this test.
            if saved_as_33(&saved) == saved_as_33(&text) {
                same_bytes += 1;
            }
        }
    }
    assert!(loaded_count > 150, "only {loaded_count} files load");
    assert!(current >= 20, "only {current} files of the current version");
    assert!(
        same_bytes >= 7,
        "only {same_bytes} files save the very bytes they hold; there were 7"
    );
    for name in ["sample.dcv", "drawing.dcv", "relief.dcv"] {
        let text = std::fs::read_to_string(v33(name)).unwrap();
        let loaded = load(text.as_bytes()).unwrap();
        assert_eq!(
            saved_as_33(&save(&loaded.project).unwrap()),
            at_current(&text),
            "{name}"
        );
    }
}
