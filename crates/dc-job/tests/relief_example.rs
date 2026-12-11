// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The start screen's example with a model (phase 7 functional spec,
//! capability 154; `docs/specs/phase-7/design.md`, "Slices → 7"):
//! `tests/fixtures/relief.dcv`, a small relief on its stock, with the
//! one operation phase 7 can cut round a model before its surface
//! operations exist: a Profile outside the model's outline, with tabs
//! (capability 134). The model is built here, from arithmetic alone;
//! the tool and the Profile's settings are the plaque's own *1/4 end
//! mill* and *Cut out*, read from `tests/fixtures/plaque.dcv`, so no
//! feed is made up here. The committed file is held to the same bytes;
//! nothing of it comes from a modelling program or from anyone's bench.
//! To write it again after changing the builder:
//!
//! ```sh
//! DC_BLESS=1 cargo test -p dc-job --test relief_example
//! ```

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_import::model::{MeshBody, MeshFile, RawMesh};
use dc_job::model::{MeshChoice, is_open, placement};
use dc_job::project_from;
use dc_project::{MeshUnits, Operation, PostProcessorRef, Project, Units, UpAxis, validate};

use common::{load_dcv, repo_root};

/// The tile's side, mm, and how many squares its top is divided into
/// along each.
const SIDE_MM: f32 = 60.0;
const SQUARES: u32 = 32;
/// The plate under the relief, and the most the relief rises above it,
/// mm.
const PLATE_MM: f32 = 2.0;
const RISE_MM: f32 = 6.0;

/// The relief's height at `(u, v)`, each from −1 to 1 across the tile: a
/// pillow that falls to the plate at the edges, with a pattern of four
/// rounded bosses pressed into it. Polynomials only, so every machine
/// gets the same numbers: no sine or exponential is asked of a maths
/// library.
fn height_mm(u: f32, v: f32) -> f32 {
    let pillow = (1.0 - u * u) * (1.0 - v * v);
    // The fourth Chebyshev polynomial: 1 at the middle and the ends,
    // −1 between, so the product makes a three-by-three of rises.
    let wave = |t: f32| 8.0 * t * t * t * t - 8.0 * t * t + 1.0;
    PLATE_MM + RISE_MM * pillow * (0.75 + 0.25 * wave(u) * wave(v))
}

/// The tile as a closed mesh: its top a grid of squares, each two
/// triangles; four walls down to Z = 0; and its underside a fan from the
/// middle. Wound counter-clockwise from outside.
fn relief() -> RawMesh {
    let n = SQUARES;
    let at = |i: u32, j: u32| j * (n + 1) + i;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            // Exact at the ends: the edges are at the plate's height.
            #[allow(clippy::cast_precision_loss, reason = "a count of 32")]
            let (u, v) = (
                2.0 * i as f32 / n as f32 - 1.0,
                2.0 * j as f32 / n as f32 - 1.0,
            );
            positions.push([
                (u + 1.0) * SIDE_MM / 2.0,
                (v + 1.0) * SIDE_MM / 2.0,
                height_mm(u, v),
            ]);
        }
    }
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    // The rim, counter-clockwise seen from above, and the same points on
    // the floor under it.
    let mut rim: Vec<u32> = Vec::new();
    rim.extend((0..n).map(|i| at(i, 0)));
    rim.extend((0..n).map(|j| at(n, j)));
    rim.extend((0..n).map(|i| at(n - i, n)));
    rim.extend((0..n).map(|j| at(0, n - j)));
    let first_floor = u32::try_from(positions.len()).unwrap();
    for &top in &rim {
        let [x, y, _] = positions[top as usize];
        positions.push([x, y, 0.0]);
    }
    let middle = u32::try_from(positions.len()).unwrap();
    positions.push([SIDE_MM / 2.0, SIDE_MM / 2.0, 0.0]);
    let count = u32::try_from(rim.len()).unwrap();
    for k in 0..count {
        let next = (k + 1) % count;
        let (top, top_next) = (rim[k as usize], rim[next as usize]);
        let (floor, floor_next) = (first_floor + k, first_floor + next);
        // The wall, facing out.
        triangles.push([floor, floor_next, top_next]);
        triangles.push([floor, top_next, top]);
        // The underside, facing down.
        triangles.push([middle, floor_next, floor]);
    }
    RawMesh::new(positions, triangles).expect("the relief is a mesh")
}

/// The example: what *New from model…* makes of the relief, in
/// millimetres, with the plaque's quarter-inch end mill and its *Cut
/// out* turned on the relief: an Outside Profile through the stock,
/// held by four tabs.
fn example() -> Project {
    let file = MeshFile {
        bodies: vec![MeshBody {
            name: None,
            mesh_f32: relief(),
            placement: None,
        }],
        units: None,
        notes: Vec::new(),
    };
    let choice = MeshChoice {
        name: "relief".into(),
        units: Some(MeshUnits::Mm),
        up: UpAxis::Z,
        flipped: false,
    };
    let mut project = project_from::mesh(
        &file,
        &choice,
        None,
        PostProcessorRef::latest("grblhal").expect("a bundled post"),
        Units::Mm,
    )
    .expect("the relief makes a project");

    let plaque = load_dcv(&repo_root().join("tests/fixtures/plaque.dcv"));
    let mut tool = plaque
        .tools
        .iter()
        .find(|tool| tool.name == "1/4 end mill")
        .expect("the plaque's end mill")
        .clone();
    tool.id = dc_project::ToolId::new("t1");
    let Some(Operation::Profile(cut_out)) =
        plaque.operations.iter().find(|op| op.name() == "Cut out")
    else {
        panic!("the plaque's Cut out is a Profile");
    };
    let mut cut_out = cut_out.clone();
    cut_out.id = dc_project::OperationId::new("op1");
    cut_out.tool = tool.id.clone();
    cut_out.targets = vec![project.instances[0].id.clone()];
    cut_out.depth_mm = project.stock.thickness_mm;
    project.heights = plaque.heights.clone();
    project.tools.push(tool);
    project.operations.push(Operation::Profile(cut_out));
    // Its tab request placed, as every command that saves places it.
    let (placed, warnings) =
        dc_cam::placed_tabs::place_requests(&project).expect("the tabs are placed");
    assert!(warnings.is_empty(), "{warnings:?}");
    placed
}

/// The committed example is the one built here, byte for byte, and it
/// is a project a user can open: valid, with one closed model that has
/// no overhang, standing from the stock's bottom to its top, and no
/// operation yet.
#[test]
fn the_relief_example_is_built_from_code() {
    let project = example();
    let text = dc_project::save(&project).expect("it saves");
    let path = repo_root().join("tests/fixtures/relief.dcv");
    if std::env::var_os("DC_BLESS").is_some() {
        std::fs::write(&path, &text).expect("written");
    }
    let committed = std::fs::read_to_string(&path).expect("the committed example");
    // Committed at format 33, which 34 reads unchanged: the version
    // line differs, and the lines 34 gave Profiles and carves.
    assert!(
        committed.replacen(
            "\"version\": 33,",
            &format!("\"version\": {},", dc_project::CURRENT_VERSION),
            1
        ) == dc_project::test_support::without_format_34_lines(&text),
        "tests/fixtures/relief.dcv is not what this test builds; run it with DC_BLESS=1"
    );

    let loaded = dc_project::load(committed.as_bytes()).expect("it loads");
    assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    let problems = validate(&loaded.project);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(loaded.project.models.len(), 1);
    assert_eq!(loaded.project.operations.len(), 1, "the cut-out");
    // Ready to look round: it builds with no error, as `check` has it.
    let built = dc_job::build(
        &loaded.project,
        dc_job::ProgramSplit::ProjectDefault,
        common::DATE,
    );
    assert!(!built.findings.has_errors(), "{:?}", built.findings.errors);
    assert!(
        loaded.project.models[0].source.is_none(),
        "no file behind it"
    );
    assert!(!is_open(&relief()), "its skin is closed");
    let mesh = loaded.project.models[0]
        .local_mesh()
        .expect("readable")
        .expect("a mesh");
    assert!(!mesh.has_overhang());
    let placed = placement(&loaded.project, &loaded.project.instances[0].id).expect("placed");
    assert!((placed.size_mm[0] - 60.0).abs() < 1e-6);
    assert!(
        (placed.size_mm[2] - 8.0).abs() < 1e-3,
        "{:?}",
        placed.size_mm
    );
    assert_eq!(placed.top_mm, Some(0.0));
    assert!(text.len() < 120_000, "a small file: {} bytes", text.len());
}
