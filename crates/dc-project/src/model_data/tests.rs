// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/modelOrientation.test.ts

//! Tests of a project's models: what is stored, and what
//! [`Model::local_mesh`] and [`Model::local_heights`] make of it
//! (`docs/specs/phase-7/design.md`, "Test plan → Format 33 (slice 2)").
//!
//! The turns are ported from `modelOrientation.test.ts`, sections 1, 3
//! and 4. Upstream turns a mesh whose Y was negated at import, so the
//! same matrix turns its model the other way as its user sees it; here
//! the frame is the file's own, right-handed and Y-up, and each expected
//! value below is derived in that frame. The bounds come out as
//! upstream's do, because a box's extent does not say which way it
//! turned; the marked corners are what hold the direction.

use super::*;
use crate::test_support::{
    RELIEF_PICTURE_PNG_BASE64, box_buffers, box_model, gray_png_base64, gray16_png_base64,
    heightmap_model, relief_picture_samples, relief_project,
};
use crate::{History, Project};
use dc_geometry::Box3;

/// How close two lengths in millimetres are to count as the same: far
/// under the `f32` the buffers hold.
const TOLERANCE_MM: f64 = 1e-9;

fn mesh_of_model(model: &Model) -> TriMesh {
    model.local_mesh().unwrap().expect("a mesh model")
}

fn mesh_settings(model: &mut Model) -> &mut MeshModel {
    match &mut model.shape {
        ModelShape::Mesh(mesh) => mesh,
        ModelShape::Heightmap(_) | ModelShape::Contour(_) => panic!("a mesh model"),
    }
}

fn heightmap_settings(model: &mut Model) -> &mut HeightmapModel {
    match &mut model.shape {
        ModelShape::Heightmap(heightmap) => heightmap,
        ModelShape::Mesh(_) | ModelShape::Contour(_) => panic!("a heightmap model"),
    }
}

fn assert_bounds(bounds: Box3, min: [f64; 3], max: [f64; 3], case: &str) {
    let got = [
        bounds.min.x,
        bounds.min.y,
        bounds.min.z,
        bounds.max.x,
        bounds.max.y,
        bounds.max.z,
    ];
    let want = [min[0], min[1], min[2], max[0], max[1], max[2]];
    for (k, (got, want)) in got.iter().zip(want).enumerate() {
        assert!(
            (got - want).abs() < TOLERANCE_MM,
            "{case}: bound {k} is {got}, not {want} ({bounds:?})"
        );
    }
}

fn assert_point(got: Point3, want: [f64; 3], case: &str) {
    let close = (got.x - want[0]).abs() < TOLERANCE_MM
        && (got.y - want[1]).abs() < TOLERANCE_MM
        && (got.z - want[2]).abs() < TOLERANCE_MM;
    assert!(close, "{case}: {got:?}, not {want:?}");
}

/// Six times the volume a mesh encloses, by the divergence theorem:
/// above 0 for a closed mesh whose faces are wound counter-clockwise
/// seen from outside, and below 0 for its mirror image.
fn six_volumes(mesh: &TriMesh) -> f64 {
    mesh.corners()
        .map(|[a, b, c]| {
            a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                + a.z * (b.x * c.y - b.y * c.x)
        })
        .sum()
}

/// A mesh is stored as the file's own numbers: `f32` triples and `u32`
/// triples, little-endian, in base64. They come back bit for bit, and
/// the model reads back from the file as itself.
#[test]
fn a_mesh_round_trips_through_base64() {
    // One position, by hand: 1.0, 2.0 and 3.0 are 3f800000, 40000000 and
    // 40400000, each written low byte first.
    let one = MeshData::from_buffers(&[[1.0, 2.0, 3.0]], &[[0, 0, 0]]);
    assert_eq!(one.vertices_base64(), "AACAPwAAAEAAAEBA");
    assert_eq!(one.triangles_base64(), "AAAAAAAAAAAAAAAA");

    // Numbers an `f64` round trip through text would not keep.
    let positions = vec![
        [0.1_f32, -2.5e-7, 1.0e9],
        [f32::MIN_POSITIVE, 7.123_456_7, -0.0],
        [20.0, 10.0, 4.0],
    ];
    let triangles = vec![[0_u32, 1, 2], [2, 1, 0]];
    let data = MeshData::from_buffers(&positions, &triangles);
    let (read_positions, read_triangles) = data.buffers().unwrap();
    for (read, written) in read_positions.iter().zip(&positions) {
        for (read, written) in read.iter().zip(written) {
            assert_eq!(
                read.to_bits(),
                written.to_bits(),
                "{read} against {written}"
            );
        }
    }
    assert_eq!(read_triangles, triangles);
    assert_eq!(
        data.counts().unwrap(),
        MeshCounts {
            positions: 3,
            triangles: 2
        }
    );

    // In the file: an object tagged `mesh`, its settings, then the two
    // strings; and it reads back equal.
    let model = box_model(20.0, 10.0, 4.0);
    let json = serde_json::to_value(&model).unwrap();
    assert_eq!(json["shape"]["kind"], "mesh");
    assert_eq!(json["shape"]["units"], "mm");
    assert_eq!(json["shape"]["up"], "z");
    assert_eq!(json["source"], serde_json::Value::Null);
    let keys: Vec<&String> = json["shape"]["data"].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["vertices_base64", "triangles_base64"]);
    let read: Model = serde_json::from_value(json).unwrap();
    assert_eq!(read, model);
    assert_eq!(read.key(), model.key());
    let (positions, triangles) = box_buffers(20.0, 10.0, 4.0);
    let ModelShape::Mesh(mesh) = &read.shape else {
        panic!("a mesh model")
    };
    assert_eq!(mesh.data.buffers().unwrap(), (positions, triangles));
    assert_eq!(mesh_of_model(&read).triangles().len(), 12);
}

/// Acceptance 162: a 10 × 20 × 30 block with Up as Z, Y and X, each with
/// and without the flip, has the bounds each should, and its far corner
/// (10, 20, 30) is where a right-handed turn puts it. Up is Y: `(x, y, z)
/// → (x, −z, y)`; X: `(−z, y, x)`; the flip: `(x, −y, −z)`; then Z is
/// moved so the lowest point is 0, and X and Y are not moved. No case is
/// a mirror image: the faces still look outwards.
#[test]
fn up_and_flip_give_each_blocks_bounds_and_no_mirror() {
    // (up, flipped, bounds min, bounds max, where the far corner goes)
    let cases = [
        (
            UpAxis::Z,
            false,
            [0.0, 0.0, 0.0],
            [10.0, 20.0, 30.0],
            [10.0, 20.0, 30.0],
        ),
        (
            UpAxis::Z,
            true,
            [0.0, -20.0, 0.0],
            [10.0, 0.0, 30.0],
            [10.0, -20.0, 0.0],
        ),
        (
            UpAxis::Y,
            false,
            [0.0, -30.0, 0.0],
            [10.0, 0.0, 20.0],
            [10.0, -30.0, 20.0],
        ),
        (
            UpAxis::Y,
            true,
            [0.0, 0.0, 0.0],
            [10.0, 30.0, 20.0],
            [10.0, 30.0, 0.0],
        ),
        (
            UpAxis::X,
            false,
            [-30.0, 0.0, 0.0],
            [0.0, 20.0, 10.0],
            [-30.0, 20.0, 10.0],
        ),
        (
            UpAxis::X,
            true,
            [-30.0, -20.0, 0.0],
            [0.0, 0.0, 10.0],
            [-30.0, -20.0, 0.0],
        ),
    ];
    for (up, flipped, min, max, corner) in cases {
        let case = format!("up {up:?}, flipped {flipped}");
        let mut model = box_model(10.0, 20.0, 30.0);
        let settings = mesh_settings(&mut model);
        settings.up = up;
        settings.flipped = flipped;
        let mesh = mesh_of_model(&model);
        assert_bounds(mesh.bounds(), min, max, &case);
        // Position 6 of the box is its far corner.
        assert_point(mesh.positions()[6], corner, &case);
        let volume_mm3 = six_volumes(&mesh) / 6.0;
        assert!(
            (volume_mm3 - 6000.0).abs() < 1e-6,
            "{case}: the block encloses {volume_mm3} mm³, not +6000: a mirror image"
        );
        assert!(
            (model.natural_height_mm().unwrap() - max[2]).abs() < TOLERANCE_MM,
            "{case}"
        );
    }
}

/// Acceptance 164, and `modelOrientation.test.ts` sections 1, 3 and 4.
/// The box is upstream's, 2 × 1 × 3, turned about the middle of its box,
/// (1, 0.5, 1.5), and then rested on Z = 0.
///
/// - A quarter turn about X carries +Y towards +Z (upstream's "rx=90
///   should map +Y to +Z", which in its Y-negated frame its user sees
///   the other way; here it is the right-handed turn as seen). The box
///   becomes 2 × 3 × 1: X from 0 to 2, Y from −1 to 2 as upstream's, and
///   Z from 1 to 2 before the rest, so 0 to 1.
/// - A quarter turn about Y carries +Z towards +X: 3 × 1 × 2.
/// - X is applied before Y.
/// - Quarter turns are exact: four of them are no turn, bit for bit.
#[test]
fn quarter_turns_are_exact_and_four_make_none() {
    let turned = |turn_x_deg: f64, turn_y_deg: f64| {
        let mut model = box_model(2.0, 1.0, 3.0);
        let settings = mesh_settings(&mut model);
        settings.turn_x_deg = turn_x_deg;
        settings.turn_y_deg = turn_y_deg;
        mesh_of_model(&model)
    };
    let plain = turned(0.0, 0.0);
    assert_bounds(plain.bounds(), [0.0; 3], [2.0, 1.0, 3.0], "no turn");

    let about_x = turned(90.0, 0.0);
    assert_bounds(about_x.bounds(), [0.0, -1.0, 0.0], [2.0, 2.0, 1.0], "X 90");
    // Position 3 is (0, 1, 0), on the +Y face at the bottom: +Y goes to
    // +Z, so it is on the top; −Z goes to +Y, so it is at the far Y.
    assert_point(about_x.positions()[3], [0.0, 2.0, 1.0], "X 90, +Y to +Z");
    assert!(six_volumes(&about_x) > 0.0, "a turn is no mirror");

    let about_y = turned(0.0, 90.0);
    assert_bounds(about_y.bounds(), [-0.5, 0.0, 0.0], [2.5, 1.0, 2.0], "Y 90");
    // Position 4 is (0, 0, 3), on the top: +Z goes to +X.
    assert_point(about_y.positions()[4], [2.5, 0.0, 2.0], "Y 90, +Z to +X");

    // X, then Y: the same as turning the turned box, which is not what Y
    // and then X gives.
    let both = turned(90.0, 90.0);
    let centre = Point3::new(1.0, 0.5, 1.5);
    let x_then_y = Affine3::rotate_x(90.0)
        .then(Affine3::rotate_y(90.0))
        .about(centre);
    let y_then_x = Affine3::rotate_y(90.0)
        .then(Affine3::rotate_x(90.0))
        .about(centre);
    let lowest = |map: Affine3| {
        plain
            .positions()
            .iter()
            .map(|p| map.apply(*p).z)
            .fold(f64::INFINITY, f64::min)
    };
    let mut differs = false;
    for (k, (got, from)) in both.positions().iter().zip(plain.positions()).enumerate() {
        let want = x_then_y.apply(*from);
        let want = [want.x, want.y, want.z - lowest(x_then_y)];
        assert_point(*got, want, &format!("X then Y, position {k}"));
        let other = y_then_x.apply(*from);
        differs |= (other.x - got.x).abs() > 0.5 || (other.y - got.y).abs() > 0.5;
    }
    assert!(
        differs,
        "Y then X is a different turn, or this proves nothing"
    );

    // Four quarter turns, and a whole one about each axis, are none, to
    // the bit; and each quarter on the way is within a thousandth of a
    // millimetre of a box (acceptance 164), in fact exact.
    for (turn_x_deg, turn_y_deg) in [(360.0, 0.0), (0.0, 360.0), (-360.0, 720.0)] {
        assert_eq!(
            turned(turn_x_deg, turn_y_deg).positions(),
            plain.positions(),
            "{turn_x_deg}, {turn_y_deg}"
        );
    }
    for quarters in 1..4 {
        let mesh = turned(90.0 * f64::from(quarters), 0.0);
        for p in mesh.positions() {
            for v in [p.x, p.y, p.z] {
                assert!(
                    (v * 2.0 - (v * 2.0).round()).abs() < f64::EPSILON,
                    "{quarters} quarter turns: {p:?} is not on the half-millimetre"
                );
            }
        }
    }
    // A turn that is not a number is refused, not carried into the mesh.
    let mut broken = box_model(2.0, 1.0, 3.0);
    mesh_settings(&mut broken).turn_x_deg = f64::NAN;
    assert!(matches!(broken.local_mesh(), Err(LoadError::Model { id, .. }) if id.as_str() == "m1"));
}

/// Capability 129 (the maintainer's decision of 2026-12-06): a mesh's
/// numbers are millimetres, centimetres, metres, inches or feet, and
/// each is every stored number times exactly 1, 10, 1000, 25.4 or
/// 304.8, in every direction. Each unit saves as its own word and
/// reads back, and two models that differ only in their unit have
/// different keys.
#[test]
fn each_unit_is_its_exact_factor() {
    let mut keys = Vec::new();
    for (units, factor, word) in [
        (MeshUnits::Mm, 1.0, "mm"),
        (MeshUnits::Cm, 10.0, "cm"),
        (MeshUnits::M, 1000.0, "m"),
        (MeshUnits::Inch, 25.4, "inch"),
        (MeshUnits::Ft, 304.8, "ft"),
    ] {
        assert_eq!(
            units.mm_per_unit().to_bits(),
            f64::to_bits(factor),
            "{word}"
        );
        assert_eq!(units.tag(), word);
        assert_eq!(
            serde_json::to_value(units).unwrap(),
            serde_json::Value::from(word)
        );
        assert_eq!(
            serde_json::from_value::<MeshUnits>(serde_json::Value::from(word)).unwrap(),
            units
        );
        let mut model = box_model(1.0, 2.0, 3.0);
        mesh_settings(&mut model).units = units;
        let mesh = mesh_of_model(&model);
        let top = [factor, 2.0 * factor, 3.0 * factor];
        let bounds = mesh.bounds();
        for (got, want) in [
            (bounds.max.x - bounds.min.x, top[0]),
            (bounds.max.y - bounds.min.y, top[1]),
            (bounds.max.z - bounds.min.z, top[2]),
        ] {
            assert!(
                (got - want).abs() <= 1e-12 * factor,
                "{word}: {got} for {want}"
            );
        }
        assert!(
            (model.natural_height_mm().unwrap() - 3.0 * factor).abs() <= 1e-12 * factor,
            "{word}"
        );
        keys.push(model.key());
    }
    assert_eq!(MeshUnits::ALL.len(), keys.len());
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 5, "each unit is a different model");
}

/// Capability 129: a mesh in inches is every stored number × 25.4, in
/// every direction, and the stored numbers stay the file's.
#[test]
fn inches_are_25_4() {
    let mut model = box_model(1.0, 2.0, 3.0);
    mesh_settings(&mut model).units = MeshUnits::Inch;
    let mesh = mesh_of_model(&model);
    assert_bounds(mesh.bounds(), [0.0; 3], [25.4, 50.8, 76.2], "inches");
    assert!((model.natural_height_mm().unwrap() - 76.2).abs() < TOLERANCE_MM);
    let ModelShape::Mesh(settings) = &model.shape else {
        panic!("a mesh model")
    };
    assert_eq!(settings.data.buffers().unwrap().0[6], [1.0, 2.0, 3.0]);
    assert_ne!(
        model.key(),
        box_model(1.0, 2.0, 3.0).key(),
        "the units count"
    );
}

/// A model's geometry is behind an `Arc`, so the snapshots undo keeps
/// hold one copy of it between them, however many there are: a clone of
/// a project copies a pointer, and so does every snapshot pushed.
/// Reading a file makes its own copy, equal to the first.
#[test]
fn snapshots_share_a_models_payload() {
    fn payloads(project: &Project) -> (&Arc<MeshData>, &Arc<PictureData>) {
        let mesh = project.models.iter().find_map(|m| match &m.shape {
            ModelShape::Mesh(mesh) => Some(&mesh.data),
            ModelShape::Heightmap(_) | ModelShape::Contour(_) => None,
        });
        let picture = project.models.iter().find_map(|m| match &m.shape {
            ModelShape::Heightmap(heightmap) => Some(&heightmap.picture),
            ModelShape::Mesh(_) | ModelShape::Contour(_) => None,
        });
        (mesh.unwrap(), picture.unwrap())
    }
    let project = relief_project();
    let key = project.models[0].key();
    let mut history = History::new(project.clone());
    for step in 0..5 {
        let mut next = history.current().clone();
        next.name = format!("Relief {step}");
        history.push(next);
    }
    let (mesh, picture) = payloads(&project);
    let (current_mesh, current_picture) = payloads(history.current());
    assert!(Arc::ptr_eq(mesh, current_mesh));
    assert!(Arc::ptr_eq(picture, current_picture));
    // This project, and the six snapshots of the history.
    assert_eq!(Arc::strong_count(mesh), 7);
    assert_eq!(Arc::strong_count(picture), 7);
    // Changing a setting of the model shares the payload still.
    let mut turned = history.current().clone();
    mesh_settings(&mut turned.models[0]).turn_x_deg = 90.0;
    assert!(Arc::ptr_eq(payloads(&turned).0, mesh));
    assert_ne!(turned.models[0].key(), key, "the turn counts");
    assert_eq!(history.current().models[0].key(), key);

    // A file writes the payload in place and reads it as its own copy.
    let text = crate::save(&project).unwrap();
    let loaded = crate::load(text.as_bytes()).unwrap().project;
    assert_eq!(loaded, project);
    assert!(!Arc::ptr_eq(payloads(&loaded).0, mesh));
    assert_eq!(loaded.models[0].key(), key);
}

/// Acceptance 165. The relief's picture is the 16 levels it says, none
/// of which an 8-bit picture holds; a 16-bit picture keeps levels one
/// part in 65,535 apart. Gamma 2 puts mid-grey at a quarter. Black can
/// be the top. Smoothing changes the heights and leaves the stored
/// picture as it was.
#[test]
fn gamma_and_smoothing_shape_the_heights_and_not_the_picture() {
    let heights = |model: &Model| model.local_heights().unwrap().expect("a heightmap");

    let relief = heightmap_model(RELIEF_PICTURE_PNG_BASE64.to_owned(), 20.0, 20.0);
    let read = heights(&relief);
    assert_eq!((read.width_px, read.height_px), (4, 4));
    for (k, (got, sample)) in read
        .height_fractions
        .iter()
        .zip(relief_picture_samples())
        .enumerate()
    {
        let want = f64::from(sample) / 65_535.0;
        assert!((got - want).abs() < 1e-15, "pixel {k}: {got}, not {want}");
    }
    assert!((relief.natural_height_mm().unwrap() - 1.0).abs() < f64::EPSILON);
    assert_eq!(relief.local_mesh().unwrap(), None);
    assert_eq!(box_model(1.0, 1.0, 1.0).local_heights().unwrap(), None);

    // Black, one level up, mid-grey, white.
    let samples = [0_u16, 1, 32_768, 65_535];
    let mut model = heightmap_model(gray16_png_base64(4, 1, &samples), 40.0, 10.0);
    let stored = model.clone();
    let linear = heights(&model).height_fractions;
    assert!(linear[0].abs() < f64::EPSILON);
    assert!((linear[1] - 1.0 / 65_535.0).abs() < 1e-18, "{}", linear[1]);
    assert!((linear[3] - 1.0).abs() < f64::EPSILON);

    heightmap_settings(&mut model).gamma = 2.0;
    let curved = heights(&model).height_fractions;
    let mid = 32_768.0_f64 / 65_535.0;
    assert!((curved[2] - mid * mid).abs() < 1e-15, "{}", curved[2]);
    assert!((curved[2] - 0.25).abs() < 1e-4);
    assert!(curved[0].abs() < f64::EPSILON && (curved[3] - 1.0).abs() < f64::EPSILON);

    // Black on top: each height is its complement, after the curve.
    heightmap_settings(&mut model).white_is_high = false;
    let inverted = heights(&model).height_fractions;
    for (k, (inverted, curved)) in inverted.iter().zip(&curved).enumerate() {
        assert!((inverted - (1.0 - curved)).abs() < 1e-15, "pixel {k}");
    }

    // Smoothing: a step is spread, a flat stays flat, and the heights
    // stay within 0..=1.
    let mut step = heightmap_model(
        gray16_png_base64(4, 2, &[0, 0, 65_535, 65_535, 0, 0, 65_535, 65_535]),
        40.0,
        20.0,
    );
    let sharp = heights(&step).height_fractions;
    heightmap_settings(&mut step).smoothing_px = 1.0;
    let soft = heights(&step).height_fractions;
    assert!(
        soft[1] > sharp[1] + 0.05 && soft[2] < sharp[2] - 0.05,
        "{soft:?}"
    );
    assert!(soft[0] < soft[1] && soft[1] < soft[2] && soft[2] < soft[3]);
    assert!(
        (soft[1] + soft[2] - 1.0).abs() < 1e-12,
        "even about the step"
    );
    assert!(soft.iter().all(|h| (0.0..=1.0).contains(h)));
    let mut flat = heightmap_model(gray_png_base64(3, 3, &[128; 9]), 30.0, 30.0);
    heightmap_settings(&mut flat).smoothing_px = 2.5;
    for h in heights(&flat).height_fractions {
        assert!((h - 128.0 / 255.0).abs() < 1e-12, "{h}");
    }

    // None of it touched what is stored.
    let ModelShape::Heightmap(settings) = &model.shape else {
        panic!("a heightmap")
    };
    let ModelShape::Heightmap(was) = &stored.shape else {
        panic!("a heightmap")
    };
    assert_eq!(settings.picture, was.picture);
    assert!(Arc::ptr_eq(
        &settings.picture,
        &heightmap_settings(&mut model.clone()).picture
    ));
    assert_ne!(model.key(), stored.key(), "the settings count");

    // A curve or a smoothing that is no number is refused.
    for (gamma, smoothing_px) in [(0.0, 0.0), (f64::NAN, 0.0), (1.0, -1.0)] {
        let mut broken = stored.clone();
        let settings = heightmap_settings(&mut broken);
        settings.gamma = gamma;
        settings.smoothing_px = smoothing_px;
        assert!(
            matches!(broken.local_heights(), Err(LoadError::Model { .. })),
            "gamma {gamma}, smoothing {smoothing_px}"
        );
    }
}

/// Acceptance 165: on a 2 × 2 picture over 20 × 20 mm, white and black
/// are the top and the bottom; a height is its pixel's at the pixel's
/// middle and the blend of its neighbours between middles; the picture's
/// top row is at the highest Y; and inverting swaps top and bottom.
#[test]
fn a_half_pixel_is_the_blend() {
    // Top row black, white; bottom row a third, two thirds.
    let mut model = heightmap_model(gray_png_base64(2, 2, &[0, 255, 85, 170]), 20.0, 20.0);
    let heights = model.local_heights().unwrap().unwrap();
    let at = |x: f64, y: f64| heights.at(Point::new(x, y));
    let close = |got: Option<f64>, want: f64| got.is_some_and(|got| (got - want).abs() < 1e-12);
    // The middles of the four pixels, 10 mm square.
    assert!(close(at(5.0, 15.0), 0.0), "top left is black, the bottom");
    assert!(close(at(15.0, 15.0), 1.0), "top right is white, the top");
    assert!(close(at(5.0, 5.0), 1.0 / 3.0));
    assert!(close(at(15.0, 5.0), 2.0 / 3.0));
    // Half a pixel on: the blend of two, and of all four.
    assert!(close(at(10.0, 15.0), 0.5));
    assert!(close(at(5.0, 10.0), 1.0 / 6.0));
    assert!(close(at(15.0, 10.0), 5.0 / 6.0));
    assert!(close(at(10.0, 10.0), 0.5));
    assert!(close(at(7.5, 15.0), 0.25), "a quarter of the way");
    // Past the outer middles the nearest stand in; outside is nothing.
    assert!(close(at(0.0, 20.0), 0.0));
    assert!(close(at(20.0, 20.0), 1.0));
    assert!(close(at(20.0, 0.0), 2.0 / 3.0));
    assert_eq!(at(-0.1, 10.0), None);
    assert_eq!(at(10.0, 20.1), None);
    assert_eq!(heights.sample(1, 0), Some(1.0));
    assert_eq!(heights.sample(2, 0), None);

    heightmap_settings(&mut model).white_is_high = false;
    let inverted = model.local_heights().unwrap().unwrap();
    assert!(close(inverted.at(Point::new(5.0, 15.0)), 1.0));
    assert!(close(inverted.at(Point::new(15.0, 15.0)), 0.0));
    assert!(close(inverted.at(Point::new(10.0, 10.0)), 0.5));
}

/// What a `.dcv` can hold in place of a model's geometry is refused by
/// what it is, before anything is built from it, and the verdict is
/// worked out once for a payload.
#[test]
fn geometry_that_is_not_a_model_is_refused() {
    let (positions, triangles) = box_buffers(1.0, 1.0, 1.0);
    let good = MeshData::from_buffers(&positions, &triangles);
    let reason = |data: &MeshData| data.counts().unwrap_err();

    let not_base64 = MeshData::new("AAAA*AAA".into(), good.triangles_base64().into());
    assert!(matches!(
        reason(&not_base64),
        ModelError::Base64 {
            field: "vertices_base64",
            ..
        }
    ));
    // Eight bytes are no triple.
    let ragged = MeshData::new(good.vertices_base64().into(), "AAAAAAAAAAA=".into());
    assert_eq!(
        reason(&ragged),
        ModelError::Triples {
            field: "triangles_base64",
            bytes: 8
        }
    );
    let out_of_range = MeshData::from_buffers(&positions, &[[0, 1, 8]]);
    assert_eq!(
        reason(&out_of_range),
        ModelError::Mesh(GeometryError::MeshIndexOutOfRange {
            triangle: 0,
            index: 8,
            positions: 8
        })
    );
    let not_finite = MeshData::from_buffers(&[[0.0, f32::NAN, 0.0]], &[[0, 0, 0]]);
    assert_eq!(
        reason(&not_finite),
        ModelError::Mesh(GeometryError::MeshNotFinite { position: 0 })
    );
    let empty = MeshData::from_buffers(&positions, &[]);
    assert_eq!(reason(&empty), ModelError::Mesh(GeometryError::MeshEmpty));
    // One triangle over the limit, refused by the text's length alone:
    // the characters are not base64, and nothing says so.
    let over = MeshData::new(
        good.vertices_base64().into(),
        "*".repeat((MAX_TRIANGLES + 1) * TRIPLE_BASE64_CHARS),
    );
    assert_eq!(
        reason(&over),
        ModelError::Mesh(GeometryError::MeshTooLarge {
            triangles: MAX_TRIANGLES + 1,
            limit: MAX_TRIANGLES
        })
    );
    // Asked again, the same answer, from the memo.
    assert_eq!(reason(&over), reason(&over));
    assert_eq!(good.counts(), good.clone().counts());

    let header = |png_base64: String| PictureData::new(png_base64).header();
    assert_eq!(
        header(gray16_png_base64(4, 1, &[0; 4])).unwrap().bit_depth,
        16
    );
    assert_eq!(header(gray_png_base64(4, 1, &[0; 4])).unwrap().bit_depth, 8);
    let rgb = crate::test_support::png_base64(
        1,
        1,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &[1, 2, 3],
    );
    assert_eq!(
        header(rgb).unwrap_err(),
        ModelError::NotGrayscale {
            colour: BitmapColour::Rgb,
            bit_depth: 8
        }
    );
    assert!(matches!(
        header("not a picture".into()).unwrap_err(),
        ModelError::Picture(BitmapError::Base64 { .. })
    ));
}

/// `local_heights` does not trust that validation ran: a smoothing or a
/// curve outside its limits is refused by name, before the picture is
/// decoded, so a file cannot ask for more work than
/// [`MAX_SMOOTHING_PX`] allows.
#[test]
fn settings_past_their_limits_are_refused() {
    let model = heightmap_model(RELIEF_PICTURE_PNG_BASE64.to_owned(), 20.0, 20.0);
    let refused = |gamma: f64, smoothing_px: f64| {
        let mut model = model.clone();
        let settings = heightmap_settings(&mut model);
        settings.gamma = gamma;
        settings.smoothing_px = smoothing_px;
        match model.local_heights() {
            Err(LoadError::Model {
                reason: ModelError::Setting { field, .. },
                ..
            }) => Some(field),
            Err(other) => panic!("{other:?}"),
            Ok(_) => None,
        }
    };
    for smoothing_px in [-0.1, 50.001, 1.0e12, f64::INFINITY, f64::NAN] {
        assert_eq!(
            refused(1.0, smoothing_px),
            Some("smoothing_px"),
            "{smoothing_px}"
        );
    }
    for gamma in [0.0, -2.0, 0.099, 10.001, f64::INFINITY, f64::NAN] {
        assert_eq!(refused(gamma, 0.0), Some("gamma"), "{gamma}");
    }
    for (gamma, smoothing_px) in [(MIN_GAMMA, 0.0), (MAX_GAMMA, MAX_SMOOTHING_PX), (1.0, 3.0)] {
        assert_eq!(refused(gamma, smoothing_px), None, "{gamma} {smoothing_px}");
    }
}

/// The smoothing is two passes along the axes, and it is the Gaussian
/// over the plane all the same: at the cap, [`MAX_SMOOTHING_PX`], on a
/// small picture, every height is what summing the plane's weights by
/// hand gives. The weights reach three deviations each way, 150 pixels
/// here, far past the picture's edges, where the pixel at the edge
/// stands in.
#[test]
fn smoothing_at_the_cap_is_the_plane_gaussian() {
    let (width, height) = (5_usize, 4_usize);
    let samples: Vec<u16> = (0..20_u32)
        .map(|k| u16::try_from(k * k * 163 % 65_536).unwrap())
        .collect();
    let mut model = heightmap_model(gray16_png_base64(5, 4, &samples), 50.0, 40.0);
    heightmap_settings(&mut model).smoothing_px = MAX_SMOOTHING_PX;
    let smoothed = model.local_heights().unwrap().unwrap().height_fractions;

    let sigma = MAX_SMOOTHING_PX;
    let reach = 150_i64;
    let weight = |d: i64| {
        let d = d as f64 / sigma;
        (-0.5 * d * d).exp()
    };
    let value = |column: i64, row: i64| {
        let column = usize::try_from(column.clamp(0, width as i64 - 1)).unwrap();
        let row = usize::try_from(row.clamp(0, height as i64 - 1)).unwrap();
        f64::from(samples[row * width + column]) / 65_535.0
    };
    for row in 0..height as i64 {
        for column in 0..width as i64 {
            let (mut sum, mut total) = (0.0, 0.0);
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let w = weight(dx) * weight(dy);
                    sum += w * value(column + dx, row + dy);
                    total += w;
                }
            }
            let want = sum / total;
            let got =
                smoothed[usize::try_from(row).unwrap() * width + usize::try_from(column).unwrap()];
            assert!(
                (got - want).abs() < 1e-12,
                "pixel ({column}, {row}): {got}, not {want}"
            );
        }
    }
    // Not a flat picture: the heights still differ, a little.
    assert!(smoothed.iter().any(|h| (h - smoothed[0]).abs() > 1e-6));
}
