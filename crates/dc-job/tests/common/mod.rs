// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The committed projects the slice 1 tests run over
//! (`docs/specs/phase-4/design.md`, "Test plan → dc-job (slice 1)"), read
//! from where they live: `tests/fixtures/`, `tests/golden/` and the CLI's
//! fixtures. Nothing is copied here; the byte-for-byte comparisons with
//! the CLI's own output run the binary, in
//! `crates/dreamcarve/tests/pipeline_move.rs`.

#![allow(dead_code, reason = "each test binary uses the helpers it needs")]

use std::path::{Path, PathBuf};

use dc_geometry::mesh::shapes::{self, TwoFaced};
use dc_geometry::{Point, Polyline, Transform, Vertex};
use dc_project::test_support::two_sided_project;
use dc_project::{Flip, MeshData, MeshModel, ModelShape, Operation, Project, Sides, Stock};

/// The date every compared program is exported with.
pub const DATE: &str = "2026-10-15";

/// The repository root.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The project in the `.dcv` at `path`, migrated.
pub fn load_dcv(path: &Path) -> Project {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    dc_project::load(&bytes)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .project
}

/// One committed project: its file stem (the CLI's program stem) and path.
pub type Fixture = (String, PathBuf);

/// The quick start chapters' projects, `tests/fixtures/*.dcv`.
pub fn quick_start_projects() -> Vec<Fixture> {
    ["plaque", "plaque-svg", "sign", "dc"]
        .into_iter()
        .map(|name| {
            (
                name.to_owned(),
                repo_root()
                    .join("tests/fixtures")
                    .join(format!("{name}.dcv")),
            )
        })
        .collect()
}

/// The golden cases that have a DreamCarve project,
/// `tests/golden/<case>/dreamcarve.dcv`, sorted. (The phase 1 Profile
/// cases build theirs in `dc-gcode`'s golden test.)
pub fn golden_projects() -> Vec<Fixture> {
    let mut cases: Vec<Fixture> = std::fs::read_dir(repo_root().join("tests/golden"))
        .expect("tests/golden readable")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.join("dreamcarve.dcv").is_file())
        .map(|p| {
            let name = p.file_name().expect("case").to_string_lossy().into_owned();
            (name, p.join("dreamcarve.dcv"))
        })
        .collect();
    cases.sort();
    assert!(cases.len() >= 20, "{} golden projects", cases.len());
    cases
}

/// Five version 9 corpus projects with tab requests
/// (`crates/dreamcarve/tests/fixtures/tabs-migration/`): a rectangle, a
/// square with a hole and tabs on it, a rotated circle (tab marks on
/// arcs), a star with a hole, and two parts cut pass first.
pub fn corpus_projects() -> Vec<Fixture> {
    [
        "rect-outside-climb",
        "square-with-hole-on-holes",
        "circle-rotated",
        "star-with-hole",
        "two-parts-pass-first",
    ]
    .into_iter()
    .map(|name| {
        (
            name.to_owned(),
            repo_root()
                .join("crates/dreamcarve/tests/fixtures/tabs-migration")
                .join(format!("{name}.dcv")),
        )
    })
    .collect()
}

/// The three groups above.
pub fn checked_projects() -> Vec<Fixture> {
    let mut all = quick_start_projects();
    all.extend(golden_projects());
    all.extend(corpus_projects());
    all
}

/// The two-sided fixture (`dc_project::test_support::two_sided_project`)
/// with its model `shape`, alone on a stock of `stock_mm` (width,
/// height, thickness) turned over by `flip`: the shape's own numbers
/// moved by `at` in plan, standing from `z_bottom_mm` above the bed. No
/// tab and no alignment hole: `o2` and `o3` rough and finish the top,
/// `o4` and `o5` the bottom, each to the model's edge and
/// `past_edge_mm` past the edge line.
pub fn two_faced_project(
    shape: &TwoFaced,
    stock_mm: (f64, f64, f64),
    at: Point,
    z_bottom_mm: f64,
    flip: Flip,
    past_edge_mm: f64,
) -> Project {
    let mut project = two_sided_project();
    project.stock = Stock {
        width_mm: stock_mm.0,
        height_mm: stock_mm.1,
        thickness_mm: Some(stock_mm.2),
        sides: Sides::Two { flip },
    };
    #[allow(clippy::cast_possible_truncation, reason = "a model stores f32")]
    let positions: Vec<[f32; 3]> = shape
        .mesh()
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let model = project.models.first_mut().expect("the fixture's model");
    let ModelShape::Mesh(mesh) = &model.shape else {
        panic!("the fixture's model is a mesh");
    };
    model.shape = ModelShape::Mesh(MeshModel {
        data: std::sync::Arc::new(MeshData::from_buffers(&positions, shape.mesh().triangles())),
        ..mesh.clone()
    });
    let (mut low_mm, mut high_mm) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in shape.mesh().positions() {
        low_mm = low_mm.min(p.z);
        high_mm = high_mm.max(p.z);
    }
    let outline = Polyline::new(
        shape
            .outline()
            .iter()
            .map(|p| Vertex::line(p.x, p.y))
            .collect(),
        true,
    );
    project.instances.truncate(1);
    let instance = project.instances.first_mut().expect("the model's instance");
    instance.transform = Transform::translate(at.x, at.y);
    instance.z_bottom_mm = Some(z_bottom_mm);
    instance.z_top_mm = Some(z_bottom_mm + (high_mm - low_mm));
    let of = instance.definition.clone();
    let definition = project
        .definitions
        .get_mut(&of)
        .expect("the model's definition");
    definition.profiles = vec![outline];
    project.definitions.retain(|id, _| *id == of);
    project.model_tabs.clear();
    project.operations.retain(|op| op.id().as_str() != "o1");
    for op in &mut project.operations {
        match op {
            Operation::SurfaceRough(rough) => rough.past_edge_mm = past_edge_mm,
            Operation::SurfaceFinish(finish) => finish.past_edge_mm = past_edge_mm,
            _ => {}
        }
    }
    project
}

/// Acceptance 199's ball in its block: a ball of 10 mm (48 sectors, 24
/// bands) in the middle of 60 × 60 × 26 mm, its equator, its edge line,
/// at 13 mm. The ball's own numbers are the project's: it is placed by
/// nothing.
pub fn ball_in_block(flip: Flip, past_edge_mm: f64) -> Project {
    let (ball, stock) = shapes::ball_in_block();
    two_faced_project(
        &ball,
        (stock.max.x, stock.max.y, stock.max.z),
        Point::new(0.0, 0.0),
        3.0,
        flip,
        past_edge_mm,
    )
}

/// Where the two-sided spoon stands in [`spoon_in_block`]: its own
/// numbers moved by this in plan, and its lowest point this far above
/// the bed.
pub const SPOON_AT: (f64, f64, f64) = (9.0, 41.0, 3.5);

/// The two-sided spoon, 250 × 60 × 22 mm, off both centre lines of a
/// 270 × 80 × 28 mm stock, from 3.5 to 25.5 mm: `dc_cam`'s own fixture
/// (`surface::tests::sides`).
pub fn spoon_in_block(flip: Flip, past_edge_mm: f64) -> Project {
    two_faced_project(
        &shapes::two_sided_spoon(),
        (270.0, 80.0, 28.0),
        Point::new(SPOON_AT.0, SPOON_AT.1),
        SPOON_AT.2,
        flip,
        past_edge_mm,
    )
}
