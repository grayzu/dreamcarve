// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The model files phase 7's quick starts start from
//! (`docs/specs/phase-7/functional.md`, "Documentation deliverables"),
//! in `tests/fixtures/book/`. A quick start needs a file its reader can
//! have, and none is downloaded or taken from a modelling program: each
//! is built here, from arithmetic alone, and the committed copy is held
//! to what is built. They are DreamCarve's own work, sized to nothing
//! but themselves.
//!
//! - `relief.stl`: the start screen's relief example
//!   (`tests/fixtures/relief.dcv`, built by `relief_example.rs`) as a
//!   binary STL, for "Carve a relief";
//! - `lake.png`: a depth chart of a made-up lake, 120 × 90 pixels of
//!   8-bit gray, white for the shore and darker for deeper, with an
//!   island, for "Carve a lake from a picture";
//! - `tray-1.stl`, `tray-2.stl`: a 60 × 40 × 12 mm tray whose pocket is
//!   6 mm deep and then 9 mm deep, standing in for two exports of one
//!   design from a modelling program, for "Design in a 3D modeller";
//! - `spoon.stl`: the two-sided test spoon,
//!   `dc_geometry::mesh::shapes::two_faced::two_sided_spoon` (250 × 60 ×
//!   22 mm, curved on both faces), as a binary STL, for "Carve a spoon
//!   from both sides";
//! - `lens.stl`: the generated lens of the carved-inlay addendum,
//!   `dc_geometry::mesh::shapes::hemisphere(30.0, 48, 12)` scaled to
//!   8 mm high (60 × 60 × 8 mm) and centred on (50, 50) mm, the middle of
//!   a 100 mm board, as a binary STL, for "Inlay a star into a lens".
//!
//! To write them again after changing a builder:
//!
//! ```sh
//! DC_BLESS=1 cargo test -p dc-job --test book_fixtures
//! ```

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::PathBuf;

use dc_import::model::{ModelFormat, read_heights, read_mesh};
use dc_project::Grayscale;

use common::{load_dcv, repo_root};

/// Where the files are committed.
fn book_dir() -> PathBuf {
    repo_root().join("tests/fixtures/book")
}

/// Whether the run writes the files instead of comparing them.
fn blessing() -> bool {
    std::env::var_os("DC_BLESS").is_some()
}

/// A binary STL of `triangles` under a header that starts with `title`.
/// Normals are written as zeros, as many programs write them.
fn binary_stl(title: &str, triangles: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut stl = vec![0_u8; 80];
    stl[..title.len()].copy_from_slice(title.as_bytes());
    stl.extend_from_slice(&u32::try_from(triangles.len()).unwrap().to_le_bytes());
    for corners in triangles {
        stl.extend_from_slice(&[0_u8; 12]);
        for corner in corners {
            for value in corner {
                stl.extend_from_slice(&value.to_le_bytes());
            }
        }
        stl.extend_from_slice(&[0_u8; 2]);
    }
    stl
}

/// Holds the committed `name` to `bytes`, or writes it when blessing.
fn hold(name: &str, bytes: &[u8]) {
    let path = book_dir().join(name);
    if blessing() {
        std::fs::create_dir_all(book_dir()).expect("the folder");
        std::fs::write(&path, bytes).expect("written");
    }
    let committed = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(
        committed == bytes,
        "tests/fixtures/book/{name} is not what this test builds; run it with DC_BLESS=1"
    );
}

/// The relief example's mesh, as its project holds it.
fn relief_triangles() -> Vec<[[f32; 3]; 3]> {
    let project = load_dcv(&repo_root().join("tests/fixtures/relief.dcv"));
    let mesh = project.models[0]
        .local_mesh()
        .expect("the relief reads")
        .expect("the relief is a mesh");
    mesh.corners()
        .map(|corners| {
            #[allow(clippy::cast_possible_truncation, reason = "an STL's f32")]
            corners.map(|corner| [corner.x as f32, corner.y as f32, corner.z as f32])
        })
        .collect()
}

/// The tray: a block 60 × 40 mm and `height` tall with a corner at the
/// origin, and a pocket 40 × 20 mm, `pocket` deep, in the middle of its
/// top. A closed skin of 28 triangles, wound counter-clockwise from
/// outside.
fn tray_triangles(height: f32, pocket: f32) -> Vec<[[f32; 3]; 3]> {
    let outer = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];
    let inner = [[10.0, 10.0], [50.0, 10.0], [50.0, 30.0], [10.0, 30.0]];
    let floor = height - pocket;
    let at = |xy: [f32; 2], z: f32| [xy[0], xy[1], z];
    let mut triangles = Vec::new();
    // The underside, facing down.
    triangles.push([at(outer[0], 0.0), at(outer[2], 0.0), at(outer[1], 0.0)]);
    triangles.push([at(outer[0], 0.0), at(outer[3], 0.0), at(outer[2], 0.0)]);
    for k in 0..4 {
        let next = (k + 1) % 4;
        // An outer wall.
        triangles.push([
            at(outer[k], 0.0),
            at(outer[next], 0.0),
            at(outer[next], height),
        ]);
        triangles.push([
            at(outer[k], 0.0),
            at(outer[next], height),
            at(outer[k], height),
        ]);
        // The top, a ring of four pieces round the pocket.
        triangles.push([
            at(outer[k], height),
            at(outer[next], height),
            at(inner[next], height),
        ]);
        triangles.push([
            at(outer[k], height),
            at(inner[next], height),
            at(inner[k], height),
        ]);
        // A wall of the pocket, facing into it.
        triangles.push([
            at(inner[k], floor),
            at(inner[next], height),
            at(inner[next], floor),
        ]);
        triangles.push([
            at(inner[k], floor),
            at(inner[k], height),
            at(inner[next], height),
        ]);
    }
    // The pocket's floor.
    triangles.push([
        at(inner[0], floor),
        at(inner[1], floor),
        at(inner[2], floor),
    ]);
    triangles.push([
        at(inner[0], floor),
        at(inner[2], floor),
        at(inner[3], floor),
    ]);
    triangles
}

/// The lake's side lengths, pixels.
const LAKE_PX: (u32, u32) = (120, 90);

/// How deep the lake is at `(u, v)`, each from −1 to 1 across the
/// picture, as a fraction of its deepest: 0 on the land round it and on
/// the island, rising smoothly to 1. Polynomials only, so every machine
/// makes the same picture.
fn lake_depth(u: f64, v: f64) -> f64 {
    // The basin: an oval that reaches 0.92 of the way to the picture's
    // edges, steep at the shore and flat in the middle.
    let r2 = (u * u + v * v) / (0.92 * 0.92);
    if r2 >= 1.0 {
        return 0.0;
    }
    let basin = 1.0 - r2 * r2;
    // The island: a rounded hill right of the middle whose top stands
    // out of the water.
    let (du, dv) = (u - 0.32, v + 0.08);
    let rho2 = (du * du + dv * dv) / (0.30 * 0.30);
    let hill = if rho2 < 1.0 {
        (1.0 - rho2) * (1.0 - rho2)
    } else {
        0.0
    };
    (basin * (1.0 - 1.25 * hill)).clamp(0.0, 1.0)
}

/// The depth chart: white on land, darker for deeper, top row first.
fn lake() -> Grayscale {
    let (width_px, height_px) = LAKE_PX;
    let across = |k: u32, n: u32| 2.0 * (f64::from(k) + 0.5) / f64::from(n) - 1.0;
    let mut bytes = Vec::new();
    for j in 0..height_px {
        for i in 0..width_px {
            let depth = lake_depth(across(i, width_px), across(j, height_px));
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "from 0 to 255"
            )]
            bytes.push(((1.0 - depth) * 255.0).round() as u8);
        }
    }
    Grayscale {
        width_px,
        height_px,
        bytes,
    }
}

/// `relief.stl` is the relief example's mesh, and reads back as it.
#[test]
fn the_relief_stl_is_the_relief_example() {
    let triangles = relief_triangles();
    let stl = binary_stl("DreamCarve relief example", &triangles);
    hold("relief.stl", &stl);

    let file = read_mesh(&stl, ModelFormat::Stl).expect("it reads");
    assert_eq!(file.bodies.len(), 1);
    assert_eq!(file.units, None, "an STL states no unit");
    let mesh = file.bodies[0].mesh_f32.tri_mesh().expect("a mesh");
    assert_eq!(mesh.triangles().len(), triangles.len());
    let bounds = mesh.bounds();
    for (got, want) in [
        (bounds.max.x - bounds.min.x, 60.0),
        (bounds.max.y - bounds.min.y, 60.0),
        (bounds.max.z - bounds.min.z, 8.0),
    ] {
        assert!((got - want).abs() < 1e-3, "{got} is not {want}");
    }
}

/// `lens.stl` is the generated lens: the hemisphere of radius 30 mm
/// scaled to 8 mm high, centred on (50, 50) mm with its base at Z = 0,
/// read back at that size and place.
#[test]
fn the_lens_stl_is_the_generated_lens() {
    let dome = dc_geometry::mesh::shapes::hemisphere(30.0, 48, 12);
    let triangles: Vec<[[f32; 3]; 3]> = dome
        .mesh()
        .corners()
        .map(|corners| {
            #[allow(clippy::cast_possible_truncation, reason = "an STL's f32")]
            corners.map(|c| {
                [
                    (c.x + 50.0) as f32,
                    (c.y + 50.0) as f32,
                    (c.z * 8.0 / 30.0) as f32,
                ]
            })
        })
        .collect();
    let stl = binary_stl("DreamCarve lens", &triangles);
    hold("lens.stl", &stl);

    let file = read_mesh(&stl, ModelFormat::Stl).expect("it reads");
    let mesh = file.bodies[0].mesh_f32.tri_mesh().expect("a mesh");
    let bounds = mesh.bounds();
    for (got, want) in [
        (bounds.min.x, 20.0),
        (bounds.max.x, 80.0),
        (bounds.min.y, 20.0),
        (bounds.max.y, 80.0),
        (bounds.min.z, 0.0),
        (bounds.max.z, 8.0),
    ] {
        assert!((got - want).abs() < 1e-3, "{got} is not {want}");
    }
}

/// `spoon.stl` is the generated two-sided spoon, read back at its size
/// with its faces where its closed forms put them: the tip of the bowl
/// at the origin, the handle along X, the underside at Z = 0.
#[test]
fn the_spoon_stl_is_the_generated_spoon() {
    let spoon = dc_geometry::mesh::shapes::two_faced::two_sided_spoon();
    let triangles: Vec<[[f32; 3]; 3]> = spoon
        .mesh()
        .corners()
        .map(|corners| {
            #[allow(clippy::cast_possible_truncation, reason = "an STL's f32")]
            corners.map(|corner| [corner.x as f32, corner.y as f32, corner.z as f32])
        })
        .collect();
    let stl = binary_stl("DreamCarve two-sided spoon", &triangles);
    hold("spoon.stl", &stl);

    let file = read_mesh(&stl, ModelFormat::Stl).expect("it reads");
    assert_eq!(file.bodies.len(), 1, "one closed body");
    assert_eq!(file.units, None, "an STL states no unit");
    let mesh = file.bodies[0].mesh_f32.tri_mesh().expect("a mesh");
    assert_eq!(mesh.triangles().len(), spoon.mesh().triangles().len());
    let bounds = mesh.bounds();
    for (got, want) in [
        (bounds.min.x, 0.0),
        (bounds.max.x, 250.0),
        (bounds.max.y - bounds.min.y, 60.0),
        (bounds.min.z, 0.0),
        (bounds.max.z, 22.0),
    ] {
        assert!((got - want).abs() < 1e-3, "{got} is not {want}");
    }
}

/// The two trays are closed, the size the chapter says, and differ only
/// in how deep the pocket is.
#[test]
fn the_trays_are_one_design_twice() {
    for (name, pocket) in [("tray-1.stl", 6.0_f32), ("tray-2.stl", 9.0)] {
        let triangles = tray_triangles(12.0, pocket);
        assert_eq!(triangles.len(), 28);
        let stl = binary_stl("DreamCarve tray", &triangles);
        hold(name, &stl);

        let file = read_mesh(&stl, ModelFormat::Stl).expect("it reads");
        let mesh = file.bodies[0].mesh_f32.tri_mesh().expect("a mesh");
        let bounds = mesh.bounds();
        assert_eq!(
            (bounds.min.x, bounds.min.y, bounds.min.z),
            (0.0, 0.0, 0.0),
            "{name}"
        );
        assert_eq!(
            (bounds.max.x, bounds.max.y, bounds.max.z),
            (60.0, 40.0, 12.0),
            "{name}"
        );
        // The pocket's floor is the lowest face that looks up inside it.
        let floor = triangles
            .iter()
            .flatten()
            .filter(|corner| corner[0] > 5.0 && corner[0] < 55.0 && corner[2] < 12.0)
            .map(|corner| corner[2])
            .fold(f32::INFINITY, f32::min);
        assert!((floor - (12.0 - pocket)).abs() < 1e-6, "{name}: {floor}");
    }
}

/// `lake.png` reads as the picture built here: its corners land, its
/// middle deep water, its island dry.
#[test]
fn the_lake_is_a_depth_chart() {
    let picture = lake();
    let path = book_dir().join("lake.png");
    if blessing() {
        std::fs::create_dir_all(book_dir()).expect("the folder");
        let png = dc_import::bitmap::encode(&picture).expect("it encodes");
        std::fs::write(&path, png).expect("written");
    }
    // A PNG's bytes depend on the encoder's version, so the committed
    // file is held to what it reads as.
    let committed = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let read = read_heights(&committed, ModelFormat::Png).expect("it reads");
    assert!(read.notes.is_empty(), "{:?}", read.notes);
    assert_eq!(
        (read.picture.width_px, read.picture.height_px),
        LAKE_PX,
        "run with DC_BLESS=1"
    );
    let built: Vec<u16> = picture.bytes.iter().map(|&b| u16::from(b) * 257).collect();
    assert!(
        read.picture.samples == built,
        "tests/fixtures/book/lake.png is not what this test builds; run it with DC_BLESS=1"
    );

    let at = |i: u32, j: u32| picture.bytes[(j * LAKE_PX.0 + i) as usize];
    assert_eq!(at(0, 0), 255, "the corner is land");
    assert!(at(30, 45) < 40, "open water is dark: {}", at(30, 45));
    assert_eq!(at(79, 41), 255, "the island's top is dry");
    assert_eq!(picture.bytes.iter().copied().min(), Some(0), "the deepest");
}
