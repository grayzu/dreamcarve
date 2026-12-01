// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Seeing a model (`docs/specs/phase-7/design.md`, "Algorithms → Seeing
//! a model" and "Slices → 7"; functional spec, capability 133,
//! acceptance 167): the picture of a model from above, and a placed
//! model's heights on a grid of the board.

use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Rect, Transform, assert_approx_eq};
use dc_project::Grayscale;

use super::*;
use crate::model::{TOP_VIEW_MAX_PX, TopView, is_open, top_view, world_heights};

/// The sample at column `i`, row `j` from the top.
fn at(picture: &Grayscale, i: u32, j: u32) -> u8 {
    picture.bytes[(j * picture.width_px + i) as usize]
}

/// A cone 20 mm in radius and 20 mm high, its slope 45°, as a model.
fn cone() -> Model {
    let cone = shapes::cone(20.0, 20.0, 64);
    let placed = place_mesh(
        &stocked(30.0),
        &file_of(std::slice::from_ref(cone.mesh())),
        &in_mm("cone"),
        None,
    )
    .expect("the cone is placed");
    placed.models[0].clone()
}

/// A cone's picture is its view from straight above: as wide as it is
/// long, every pixel of its base lit and none beyond it, its heights the
/// same on either side of its middle and highest at its apex, which is
/// also the brightest pixel, facing straight up. The light comes from
/// the upper left of a Y-up drawing: the slope that faces it is brighter
/// than the one that faces away.
#[test]
fn a_cones_picture_is_brightest_at_its_apex_and_symmetric() {
    let TopView {
        plan,
        shade,
        heights,
    } = top_view(&cone(), 65).expect("a picture");
    let heights = heights.expect("a mesh carries its heights");
    assert_eq!((shade.width_px, shade.height_px), (65, 65));
    assert_eq!((heights.width_px, heights.height_px), (65, 65));
    assert_approx_eq!(plan.min.x, -20.0, 1e-9);
    assert_approx_eq!(plan.max.y, 20.0, 1e-9);

    // The apex is the middle pixel: the highest, and the brightest.
    assert_eq!(at(&heights, 32, 32), 255, "the apex is the highest");
    let brightest = *shade.bytes.iter().max().unwrap();
    assert_eq!(at(&shade, 32, 32), brightest, "the apex is the brightest");
    for j in 0..65 {
        for i in 0..65 {
            if (i, j) != (32, 32) {
                assert!(at(&heights, i, j) < 255, "pixel {i}, {j} is under the apex");
            }
            // Mirrored across the middle column and the middle row.
            let (mirror_i, mirror_j) = (64 - i, 64 - j);
            for (a, b) in [(mirror_i, j), (i, mirror_j)] {
                let (here, there) = (i16::from(at(&heights, i, j)), i16::from(at(&heights, a, b)));
                assert!(
                    (here - there).abs() <= 1,
                    "pixel {i}, {j} is {here} and its mirror {a}, {b} is {there}"
                );
            }
        }
    }
    // Off the base there is no surface; on it every pixel is lit.
    assert_eq!(at(&heights, 0, 0), 0, "a corner is off the cone");
    assert_eq!(at(&heights, 64, 64), 0);
    assert!(at(&heights, 32, 2) > 0, "the rim is on it");
    assert!(at(&shade, 32, 2) >= 46, "nothing lit is darker than 0.18");
    // Heights fall from the apex to the rim.
    assert!(at(&heights, 40, 32) > at(&heights, 55, 32));
    // The picture's top row is the highest Y, and the light is up and to
    // the left: the upper-left slope is brighter than the lower-right.
    assert!(
        at(&shade, 20, 20) > at(&shade, 44, 44),
        "lit from the upper left: {} against {}",
        at(&shade, 20, 20),
        at(&shade, 44, 44)
    );
}

/// The picture is never longer than its limit, whatever is asked.
#[test]
fn a_picture_is_held_to_its_longest_side() {
    let view = top_view(&cone(), 50_000).expect("a picture");
    assert_eq!(
        view.shade.width_px.max(view.shade.height_px),
        TOP_VIEW_MAX_PX
    );
    let small = top_view(&cone(), 0).expect("a picture of one pixel");
    assert_eq!((small.shade.width_px, small.shade.height_px), (1, 1));
}

/// A heightmap's picture is its own: the stored brightness, white where
/// the file is white whichever end stands higher, over its footprint,
/// with no heights beside it since it is not tinted.
#[test]
fn a_heightmaps_picture_is_its_own() {
    let samples = [0, 21_845, 43_690, 65_535, 65_535, 43_690, 21_845, 0];
    let file = picture(4, 2, &samples);
    for (white_at_mm, black_at_mm) in [(1.0, 5.0), (5.0, 1.0)] {
        let choice = HeightmapChoice {
            white_at_mm,
            black_at_mm,
            ..relief()
        };
        let placed = place_heightmap(&stocked(12.0), &file, &choice, None).expect("placed");
        let view = top_view(&placed.models[0], 1024).expect("a picture");
        assert!(view.heights.is_none(), "a heightmap is drawn as it is");
        assert_eq!((view.shade.width_px, view.shade.height_px), (4, 2));
        assert_eq!(
            view.shade.bytes,
            [0, 85, 170, 255, 255, 170, 85, 0],
            "white at {white_at_mm}, black at {black_at_mm}"
        );
        assert_eq!(
            view.plan,
            Rect {
                min: Point::new(0.0, 0.0),
                max: Point::new(20.0, 10.0),
            }
        );
    }
    // A picture larger than is asked for is thinned, its shape kept.
    let wide: Vec<u16> = (0..64_u16).map(|k| k * 1000).collect();
    let placed =
        place_heightmap(&stocked(12.0), &picture(16, 4, &wide), &relief(), None).expect("placed");
    let view = top_view(&placed.models[0], 8).expect("a picture");
    assert_eq!((view.shade.width_px, view.shade.height_px), (8, 2));
}

/// A placed model's heights on a grid of the board are the model's own
/// where it stands and nothing elsewhere: a cone's follow its slope from
/// the instance's bottom to its top, and a heightmap's are its two
/// depths, turned with its instance.
#[test]
fn a_placed_models_heights_are_on_the_boards_grid() {
    let mut project = stocked(30.0);
    let cone = shapes::cone(20.0, 20.0, 64);
    let placed = place_mesh(
        &project,
        &file_of(std::slice::from_ref(cone.mesh())),
        &in_mm("cone"),
        None,
    )
    .expect("placed");
    project = add(&project, &placed).expect("added");
    let id = placed.instances[0].id.clone();
    // Moved onto the board: its middle at (40, 30).
    let moved = project
        .instances
        .iter_mut()
        .find(|i| i.id == id)
        .expect("the instance");
    moved.transform = Transform::translate(40.0, 30.0);
    let area = Rect {
        min: Point::new(0.0, 0.0),
        max: Point::new(80.0, 60.0),
    };
    let cell_mm = 0.5;
    let grid = world_heights(&project, &id, area, cell_mm).expect("heights");
    assert_eq!((grid.nx(), grid.ny()), (160, 120));
    // The top is at the stock top, 30 mm, and the base 20 mm under it.
    for (x, y) in [(40.2, 30.2), (48.0, 30.0), (40.0, 22.0), (52.0, 38.0)] {
        let p = Point::new(x, y);
        let (i, j) = grid.cell_at(p).expect("on the grid");
        let got = grid.z_mm(i, j).expect("on the cone");
        let exact = 10.0
            + cone
                .top_mm(Point::new(x - 40.0, y - 30.0))
                .expect("on the cone");
        // The highest over the cell: at or above the model at its
        // middle, by no more than the cone rises across a cell.
        assert!(
            got >= exact - 1e-6 && got <= exact + cell_mm * 2.0_f64.sqrt() + 1e-6,
            "at {p:?}: {got} against {exact}"
        );
    }
    assert_eq!(
        grid.z_mm(2, 2),
        None,
        "nothing stands at the board's corner"
    );
    let (i, j) = grid.cell_at(Point::new(40.0, 52.0)).expect("on the grid");
    assert_eq!(grid.z_mm(i, j), None, "nor beyond the cone's rim");

    // A heightmap: black on the left, white on the right, 20 × 10 mm,
    // white 1 mm and black 5 mm under a 12 mm stock top.
    let mut project = stocked(12.0);
    let file = picture(2, 1, &[0, 65_535]);
    let placed = place_heightmap(&project, &file, &relief(), None).expect("placed");
    project = add(&project, &placed).expect("added");
    let id = placed.instances[0].id.clone();
    let grid = world_heights(&project, &id, area, 1.0).expect("heights");
    let z_at = |x: f64, y: f64| {
        let (i, j) = grid.cell_at(Point::new(x, y)).expect("on the grid");
        grid.z_mm(i, j)
    };
    assert_approx_eq!(z_at(2.5, 5.5).expect("black"), 7.0, 1e-9);
    assert_approx_eq!(z_at(17.5, 5.5).expect("white"), 11.0, 1e-9);
    assert_approx_eq!(z_at(10.0, 5.5).expect("between"), 9.0, 0.21);
    assert_eq!(z_at(25.5, 5.5), None, "off the footprint");
    // Turned a quarter turn about the origin and moved back onto the
    // board, the white end is at the top.
    let turned = project
        .instances
        .iter_mut()
        .find(|i| i.id == id)
        .expect("the instance");
    turned.transform =
        Transform::rotate(std::f64::consts::FRAC_PI_2).then(Transform::translate(40.0, 10.0));
    let grid = world_heights(&project, &id, area, 1.0).expect("heights");
    let z_at = |x: f64, y: f64| {
        let (i, j) = grid.cell_at(Point::new(x, y)).expect("on the grid");
        grid.z_mm(i, j)
    };
    assert_approx_eq!(z_at(35.5, 12.5).expect("black"), 7.0, 1e-9);
    assert_approx_eq!(z_at(35.5, 27.5).expect("white"), 11.0, 1e-9);
    assert_eq!(z_at(45.5, 12.5), None);
}

/// A cube is closed, though its file writes every corner anew; a cube
/// with a face taken off has holes in its skin.
#[test]
fn a_mesh_with_a_face_missing_is_open() {
    let cube = cube_file();
    let whole = &cube.bodies[0].mesh_f32;
    assert!(!is_open(whole));
    let mut triangles = whole.triangles().to_vec();
    triangles.pop();
    let holed = RawMesh::new(whole.positions().to_vec(), triangles).expect("a mesh");
    assert!(is_open(&holed));
}
