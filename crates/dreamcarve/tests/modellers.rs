// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Checked modellers (phase 7 functional spec, capability 141 and
//! acceptance 174; `docs/specs/phase-7/design.md`, "Test plan → Links"):
//! for each program the phase names, a file it exported, kept in
//! `tests/fixtures/modellers/<program>-<version>/` with its version
//! noted, imports at the size its design gives, and a second export of
//! the changed design updates the model.
//!
//! A fixture is a pair of files a person exported from the program, by
//! the recipe in `tests/fixtures/modellers/README.md`: no test and no
//! agent can make one, and none is downloaded. A program with no fixture
//! yet is skipped, by name, with what is missing printed; the test
//! passes on the programs that are there. What is read is read through
//! the importer and nothing else: a modeller's file is another program's
//! output.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use std::path::{Path, PathBuf};

use dc_import::model::{read_mesh, sniff};
use dc_job::model::{
    MeshChoice, Reread, SourceFile, SourceStamp, add, apply_update, place_mesh, placement, update,
};
use dc_project::{MeshUnits, Project, UpAxis};

/// The programs capability 141 names, by the start of their fixture
/// folder's name, with the formats each is checked in.
const PROGRAMS: [(&str, &str, &[&str]); 5] = [
    ("solidcraft", "SolidCraft", &["3mf"]),
    ("freecad", "FreeCAD", &["3mf", "stl"]),
    ("blender", "Blender", &["stl", "obj"]),
    ("openscad", "OpenSCAD", &["3mf", "stl"]),
    ("fusion", "Fusion (personal use)", &["stl", "3mf"]),
];

/// What two sizes may differ by and be one, mm: a modeller writes 32-bit
/// floats, and a 3MF a few decimals.
const SIZE_TOL_MM: f64 = 0.01;

fn modellers_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/modellers")
}

/// One export and the export of the changed design, as a fixture's
/// `pairs.json` lists them.
#[derive(Debug)]
struct Pair {
    first: String,
    second: String,
    /// `mm` or `inch` for a file that states no unit; `None` for one
    /// that does.
    units: Option<MeshUnits>,
    first_size_mm: [f64; 3],
    second_size_mm: [f64; 3],
}

/// The pairs of the fixture folder `dir`: its `pairs.json`.
fn pairs(dir: &Path) -> Vec<Pair> {
    let text = std::fs::read_to_string(dir.join("pairs.json"))
        .unwrap_or_else(|e| panic!("{}: pairs.json: {e}", dir.display()));
    let json: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{}: pairs.json: {e}", dir.display()));
    let size = |value: &serde_json::Value| {
        let numbers: Vec<f64> = value
            .as_array()
            .expect("a size is [x, y, z]")
            .iter()
            .map(|n| n.as_f64().expect("a number"))
            .collect();
        [numbers[0], numbers[1], numbers[2]]
    };
    json["pairs"]
        .as_array()
        .expect("pairs")
        .iter()
        .map(|pair| Pair {
            first: pair["first"].as_str().expect("first").to_owned(),
            second: pair["second"].as_str().expect("second").to_owned(),
            units: match pair["units"].as_str() {
                Some("mm") => Some(MeshUnits::Mm),
                Some("inch") => Some(MeshUnits::Inch),
                Some(other) => panic!("units is `mm`, `inch` or null, not {other}"),
                None => None,
            },
            first_size_mm: size(&pair["first_size_mm"]),
            second_size_mm: size(&pair["second_size_mm"]),
        })
        .collect()
}

/// A project to place a model in: its stock deep enough for any fixture.
fn project() -> Project {
    let mut project = dc_project::test_support::sample_project();
    project.stock.thickness_mm = Some(500.0);
    project
}

/// The first file of `pair` imports at its design's size, and the
/// second updates the model to the changed design's.
fn check(dir: &Path, pair: &Pair) {
    let read = |name: &str| {
        let bytes = std::fs::read(dir.join(name))
            .unwrap_or_else(|e| panic!("{}: {name}: {e}", dir.display()));
        let head = bytes.get(..16).unwrap_or(&bytes);
        let format = sniff(name, head).unwrap_or_else(|| panic!("{name} is no model"));
        let file =
            read_mesh(&bytes, format).unwrap_or_else(|e| panic!("{}: {name}: {e}", dir.display()));
        (file, SourceStamp::of(&bytes))
    };
    let size = |project: &Project, what: &str, expected: [f64; 3]| {
        // A file of several bodies is held to the box of them all.
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        for instance in &project.instances {
            let Ok(placed) = placement(project, &instance.id) else {
                continue;
            };
            let origin = instance.transform.apply(dc_geometry::Point::new(0.0, 0.0));
            let bottom = instance.z_bottom_mm.unwrap();
            for (axis, at) in [origin.x, origin.y, bottom].into_iter().enumerate() {
                low[axis] = low[axis].min(at);
                high[axis] = high[axis].max(at + placed.size_mm[axis]);
            }
        }
        for axis in 0..3 {
            let got = high[axis] - low[axis];
            assert!(
                (got - expected[axis]).abs() <= SIZE_TOL_MM,
                "{}: {what} is {got} mm along axis {axis}, and its design says {}",
                dir.display(),
                expected[axis]
            );
        }
    };
    let (first, stamp) = read(&pair.first);
    let choice = MeshChoice {
        name: "part".into(),
        units: first.units.or(pair.units),
        up: UpAxis::Z,
        flipped: false,
    };
    let source = SourceFile {
        path: pair.first.clone(),
        stamp,
    };
    let start = project();
    let placed = place_mesh(&start, &first, &choice, Some(&source))
        .unwrap_or_else(|e| panic!("{}: {}: {e}", dir.display(), pair.first));
    let project = add(&start, &placed).expect("added");
    size(&project, &pair.first, pair.first_size_mm);

    let (second, stamp) = read(&pair.second);
    let found = update(&project, &pair.first, &Reread::Mesh(second), stamp)
        .unwrap_or_else(|e| panic!("{}: {}: {e}", dir.display(), pair.second));
    assert!(
        !found.changes.is_empty(),
        "{}: {} changes nothing",
        dir.display(),
        pair.second
    );
    let updated = apply_update(&project, &found).expect("updated");
    size(&updated, &pair.second, pair.second_size_mm);
    assert_eq!(
        updated.instances.len(),
        project.instances.len(),
        "the update keeps every instance"
    );
}

/// Every fixture folder under `root`, checked; which of [`PROGRAMS`] had
/// one, and for which formats.
fn check_all(root: &Path) -> Vec<(&'static str, Vec<String>)> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect()
        })
        .unwrap_or_default();
    folders.sort();
    let mut seen: Vec<(&'static str, Vec<String>)> = Vec::new();
    for folder in folders {
        let name = folder.file_name().unwrap().to_string_lossy().to_lowercase();
        let (_, program, _) = PROGRAMS
            .iter()
            .find(|(prefix, _, _)| name.starts_with(&format!("{prefix}-")))
            .unwrap_or_else(|| panic!("{name}: no program of capability 141 starts its name"));
        assert!(
            folder.join("README.md").is_file(),
            "{name}: a README says the version, the export steps and whose design it is"
        );
        let pairs = pairs(&folder);
        assert!(!pairs.is_empty(), "{name}: no pair of exports");
        let mut formats = Vec::new();
        for pair in &pairs {
            check(&folder, pair);
            let extension = pair.first.rsplit('.').next().unwrap().to_lowercase();
            formats.push(extension);
        }
        match seen.iter_mut().find(|(known, _)| known == program) {
            Some((_, known)) => known.extend(formats),
            None => seen.push((program, formats)),
        }
    }
    seen
}

/// Acceptance 174. Each program's folder is checked; a program, or a
/// format of one, with no fixture yet is skipped and said, since its
/// files are a person's to export
/// (`tests/fixtures/modellers/README.md`).
#[test]
fn each_modellers_file_imports_at_its_size_and_updates() {
    let seen = check_all(&modellers_dir());
    for (_, program, formats) in PROGRAMS {
        let have = seen
            .iter()
            .find(|(known, _)| *known == program)
            .map(|(_, formats)| formats.clone())
            .unwrap_or_default();
        let missing: Vec<&str> = formats
            .iter()
            .copied()
            .filter(|format| !have.iter().any(|h| h == format))
            .collect();
        if missing.is_empty() {
            println!("{program}: checked ({})", have.join(", "));
        } else {
            println!(
                "SKIPPED {program}: no exported pair for {} in tests/fixtures/modellers/. The \
                 program is not installed where this was built, and its files are the \
                 maintainer's to export: see the recipe in tests/fixtures/modellers/README.md",
                missing.join(", ")
            );
        }
    }
}

/// The check itself, on a pair DreamCarve writes: a 30 × 20 × 12 box as
/// a binary STL, and the design made 4 mm taller. A second file that is
/// not what its design says fails it.
#[test]
fn the_check_holds_a_pair_to_its_sizes() {
    let root = std::env::temp_dir().join(format!("dc-modellers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join("openscad-0.0-selftest");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("README.md"), "self-test").unwrap();
    std::fs::write(folder.join("tray-1.stl"), box_stl(30.0, 20.0, 12.0)).unwrap();
    std::fs::write(folder.join("tray-2.stl"), box_stl(30.0, 20.0, 16.0)).unwrap();
    let manifest = |second: f64| {
        format!(
            r#"{{"pairs": [{{"first": "tray-1.stl", "second": "tray-2.stl", "units": "mm",
                "first_size_mm": [30, 20, 12], "second_size_mm": [30, 20, {second}]}}]}}"#
        )
    };
    std::fs::write(folder.join("pairs.json"), manifest(16.0)).unwrap();
    assert_eq!(check_all(&root), [("OpenSCAD", vec!["stl".to_owned()])]);

    std::fs::write(folder.join("pairs.json"), manifest(18.0)).unwrap();
    let wrong = std::panic::catch_unwind(|| check_all(&root));
    assert!(wrong.is_err(), "a size that is not the design's fails");
    std::fs::remove_dir_all(&root).ok();
}

/// A binary STL of a box with a corner at the origin.
fn box_stl(x: f32, y: f32, z: f32) -> Vec<u8> {
    let corner = |k: usize| {
        [
            if k & 1 == 0 { 0.0 } else { x },
            if k & 2 == 0 { 0.0 } else { y },
            if k & 4 == 0 { 0.0 } else { z },
        ]
    };
    const FACES: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut stl = vec![0_u8; 80];
    stl.extend_from_slice(&12_u32.to_le_bytes());
    for [a, b, c, d] in FACES {
        for triangle in [[a, b, c], [a, c, d]] {
            stl.extend_from_slice(&[0_u8; 12]);
            for k in triangle {
                for value in corner(k) {
                    stl.extend_from_slice(&value.to_le_bytes());
                }
            }
            stl.extend_from_slice(&[0_u8; 2]);
        }
    }
    stl
}
