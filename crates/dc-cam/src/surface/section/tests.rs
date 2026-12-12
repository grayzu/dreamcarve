// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of the models' sections (`docs/specs/phase-7/design.md`, "Test
//! plan → The surface and the drop"). Upstream tests `modelSection.ts`
//! through its rough and its Pocket, which slice 10 ports; these hold
//! the section itself to the exact shapes.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::*;
use crate::WarningCode;
use crate::error::DenseModel;
use crate::surface::Surface;
use crate::surface::tests::{
    bare_project, finish_of, mesh_model, place, rect, wedge_at_20_30, within,
};
use dc_geometry::mesh::shapes;
use dc_geometry::{Point3, Transform, TriMesh, area_mm2, assert_approx_eq, difference};
use dc_project::test_support::{gray16_png_base64, heightmap_model};
use proptest::prelude::*;
use std::f64::consts::{PI, TAU};

/// The length of every outline of `regions`, mm.
fn perimeter_mm(regions: &[Region]) -> f64 {
    regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| c.polyline().length_mm())
        .sum()
}

/// How many corners `regions`' outlines have.
fn corners(regions: &[Region]) -> usize {
    regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| c.polyline().vertices().len())
        .sum()
}

/// Design, "Sections": used from the top down, a mesh's sections and
/// its grid's contour describe the same thing, where the model's top
/// surface is above the level. On each exact shape, at levels up its
/// height: everything in the mesh's cumulative section is in the
/// grid's contour (an outline from a grid is never inside the model),
/// and the contour is wider by no more than a band two cells wide
/// round it. The mushroom is the case that needs "cumulative": below
/// its cap the mesh's own section is its stem, and what it has passed
/// on the way down is the cap.
#[test]
fn a_meshs_cumulative_section_is_its_grids_contour() {
    let cell_mm = 0.25;
    for shape in shapes::all() {
        let mesh = shape.mesh();
        let index = SliceIndex::new(mesh);
        let plan = mesh.bounds().plan();
        let area = Rect {
            min: Point::new(plan.min.x - 1.13, plan.min.y - 1.07),
            max: Point::new(plan.max.x + 1.0, plan.max.y + 1.0),
        };
        let grid = HeightGrid::of_mesh(mesh, area, cell_mm).unwrap();
        let top_mm = mesh.bounds().max.z;
        for fraction in [0.13, 0.37, 0.61, 0.83] {
            let z_mm = top_mm * fraction;
            // From the top down to the level, forty steps and the level.
            let mut cumulative: Vec<Region> = Vec::new();
            for step in 0..=40 {
                let level_mm = top_mm - (top_mm - z_mm) * f64::from(step) / 40.0;
                let rings = mesh_rings(&index, level_mm, 0.0);
                assert_eq!(rings.open_chains, 0, "{} at {level_mm}", shape.name());
                cumulative = joined(cumulative, filled(&rings.rings));
            }
            let level_mm = z_mm + hair_mm(0.0, top_mm);
            let contour = filled(&grid_rings(&grid, level_mm, 0.0).unwrap().rings);
            let case = format!("{} at {z_mm}", shape.name());
            assert!(area_mm2(&cumulative) > 1.0, "{case}: no section");
            let inside_model = area_mm2(&difference(&cumulative, &contour, 1e-6));
            assert!(
                inside_model <= 1e-6 * (1.0 + perimeter_mm(&cumulative)),
                "{case}: {inside_model} mm² of the model is outside its grid's contour"
            );
            let wider = area_mm2(&difference(&contour, &cumulative, 1e-6));
            assert!(
                wider <= perimeter_mm(&cumulative) * 2.0 * cell_mm + 4.0 * cell_mm * cell_mm,
                "{case}: the contour is {wider} mm² wider than the model's section"
            );
        }
    }
}

/// "Sections": a mesh is cut a hair above the level, so a flat of the
/// model exactly at a level is not in that level's section: a cutter at
/// the level touches the flat and does not cut it. The stepped mesa's
/// second flat is at 9 mm; at 9 the section is the terrace above it, of
/// radius 6, and a hair below 9 it is the terrace of radius 13.
#[test]
fn a_flat_at_the_level_is_not_in_its_section() {
    let mesa = shapes::stepped_mesa(&[(20.0, 4.0), (13.0, 9.0), (6.0, 15.0)], 32);
    let index = SliceIndex::new(mesa.mesh());
    let gon = |radius: f64| 0.5 * 32.0 * radius * radius * (TAU / 32.0).sin();
    let at = |z_mm: f64| area_mm2(&filled(&mesh_rings(&index, z_mm, 0.0).rings));
    assert_approx_eq!(at(9.0), gon(6.0), 1e-6);
    assert_approx_eq!(at(8.99), gon(13.0), 1e-6);
    assert_approx_eq!(at(0.0), gon(20.0), 1e-6);
    // At its top, above it and below its bottom there is no section.
    for z_mm in [15.0, 16.0, -0.1] {
        let rings = mesh_rings(&index, z_mm, 0.0);
        assert!(
            rings.rings.is_empty() && rings.open_chains == 0,
            "at {z_mm}"
        );
    }
}

/// A tube: an outer square of walls and an inner one, each a closed
/// ring of the slice. The even-odd rule keeps the bore a hole, where a
/// non-zero union of two rings wound alike would fill it.
#[test]
fn a_hole_in_a_section_stays_a_hole() {
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    for half in [10.0, 4.0] {
        let square = [(-half, -half), (half, -half), (half, half), (-half, half)];
        for k in 0..4 {
            let (a, b) = (square[k], square[(k + 1) % 4]);
            let first = u32::try_from(positions.len()).unwrap();
            positions.extend([
                Point3::new(a.0, a.1, 0.0),
                Point3::new(b.0, b.1, 0.0),
                Point3::new(b.0, b.1, 8.0),
                Point3::new(a.0, a.1, 8.0),
            ]);
            triangles.extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
        }
    }
    let index = SliceIndex::new(&TriMesh::new(positions, triangles).unwrap());
    let rings = mesh_rings(&index, 4.0, 0.01);
    assert_eq!(rings.rings.len(), 2);
    let regions = filled(&rings.rings);
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].holes().len(), 1);
    assert_approx_eq!(area_mm2(&regions), 400.0 - 64.0, 1e-6);
    assert!(!within(&regions, Point::new(0.0, 0.0)));
    assert!(within(&regions, Point::new(7.0, 0.0)));
    // The outer comes back counter-clockwise and the hole clockwise,
    // whatever way the slice's walk went round them (ADR-0001).
    assert!(regions[0].outer().is_ccw());
    assert!(!regions[0].holes()[0].is_ccw());
}

/// The wedge with its high wall left out: a mesh with a hole in its
/// skin. Its slice at any level is three sides of a rectangle, an open
/// chain and no outline.
fn open_wedge_project() -> dc_project::Project {
    let positions = vec![
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(30.0, 0.0, 0.0),
        Point3::new(30.0, 20.0, 0.0),
        Point3::new(0.0, 20.0, 0.0),
        Point3::new(30.0, 0.0, 10.0),
        Point3::new(30.0, 20.0, 10.0),
    ];
    // The wedge's faces but the wall at its high end.
    let triangles = vec![
        [0, 3, 2],
        [0, 2, 1],
        [0, 4, 5],
        [0, 5, 3],
        [0, 1, 4],
        [3, 5, 2],
    ];
    let mut project = bare_project(100.0, 80.0, 20.0);
    project.models.push(mesh_model(
        "m1",
        &TriMesh::new(positions, triangles).unwrap(),
    ));
    place(
        &mut project,
        "w",
        Some("m1"),
        vec![rect(30.0, 20.0)],
        Transform::translate(20.0, 30.0),
        Some((5.0, 15.0)),
    );
    project
}

/// Design, "Sections", and functional 134 and 148: a mesh with a hole
/// in its skin is treated carefully. Where a level has open chains and
/// no closed outline, the model's whole outline is its section, and
/// the operation is warned once. A sound mesh gives no warning, and a
/// level that misses the model gives nothing.
#[test]
fn an_open_mesh_falls_back_to_the_outline() {
    let project = open_wedge_project();
    let surface = Surface::of_finish(&project, &finish_of(&["w"], "t2")).unwrap();
    let (sections, _) = surface.sections(0.2).unwrap();
    assert_eq!(sections.cell_mm(), None);
    let section = sections.at(10.0, 0.01, ROUGH_SECTION_BUDGET).unwrap();
    assert!(section.open_chains > 0);
    assert_approx_eq!(area_mm2(&section.regions), 600.0, 1e-6);
    // The whole outline, the low end of the ramp included, which a
    // sound wedge's section at 10 mm does not hold.
    assert!(within(&section.regions, Point::new(22.0, 40.0)));
    let [warning] = &section.warnings[..] else {
        panic!("{:?}", section.warnings);
    };
    assert_eq!(warning.code(), WarningCode::SurfaceOpenMesh);
    assert_eq!(warning.op().map(|op| op.as_str()), Some("o3"));
    // Above the model there is nothing, and nothing to warn of.
    let above = sections.at(15.5, 0.01, ROUGH_SECTION_BUDGET).unwrap();
    assert!(above.regions.is_empty() && above.warnings.is_empty());

    let sound = wedge_at_20_30();
    let surface = Surface::of_finish(&sound, &finish_of(&["w"], "t2")).unwrap();
    let (sections, _) = surface.sections(0.2).unwrap();
    let section = sections.at(10.0, 0.01, ROUGH_SECTION_BUDGET).unwrap();
    assert!(section.warnings.is_empty());
    assert_eq!(section.open_chains, 0);
    // The ramp is above 10 mm from X = 35 on.
    assert_approx_eq!(area_mm2(&section.regions), 15.0 * 20.0, 1e-3);
    assert!(!within(&section.regions, Point::new(22.0, 40.0)));
    assert!(within(&section.regions, Point::new(45.0, 40.0)));
    assert_approx_eq!(section.deviation_mm, 0.0, 1e-12);
}

/// Design, "Sections", the budgets (functional 148 and 149). A mesh's
/// level with more corners than the budget is refused, as upstream
/// refuses it: its corners can only be reduced where it was made. A
/// heightmap's is read from a grid of twice the cell, and twice again,
/// with the sampling warning, because a large picture must still cut:
/// the coarser section has fewer corners, holds all of the finer one,
/// and names both cells. Only when no coarsening brings it within the
/// budget is it refused too.
#[test]
fn a_heightmap_over_budget_coarsens_and_a_mesh_is_refused() {
    let wedge = wedge_at_20_30();
    let surface = Surface::of_finish(&wedge, &finish_of(&["w"], "t2")).unwrap();
    let (sections, _) = surface.sections(0.2).unwrap();
    // How many corners the level has is what a budget of none is told.
    let CamError::SurfaceTooDense { vertices, .. } = sections
        .at(10.0, 0.01, SectionBudget::at_most(0))
        .unwrap_err()
    else {
        panic!("a level with corners is over a budget of none");
    };
    assert!((4..=8).contains(&vertices), "{vertices}");
    assert_eq!(
        corners(
            &sections
                .at(10.0, 0.01, SectionBudget::at_most(vertices))
                .unwrap()
                .regions
        ),
        4
    );
    let refused = sections
        .at(10.0, 0.01, SectionBudget::at_most(vertices - 1))
        .unwrap_err();
    assert_eq!(
        refused,
        CamError::SurfaceTooDense {
            op: "o3".into(),
            z_mm: 10.0,
            vertices,
            budget: vertices - 1,
            model: DenseModel::Mesh,
        }
    );
    assert_eq!(
        refused.to_string(),
        format!(
            "operation `o3` cannot cut at Z 10.000 mm: its model's outline there has {vertices} corners, over the limit of {}; reduce the mesh in the program that made it, or cut a smaller part of it",
            vertices - 1
        )
    );

    // A picture of 24 × 24 pixels with no pattern, over 24 mm square at
    // (20, 20), from 3 to 6 mm: hills and hollows a pixel across.
    let samples: Vec<u16> = (0..24_u32 * 24)
        .map(|k| {
            let mixed = ((k % 24).wrapping_mul(2_654_435_761) ^ (k / 24).wrapping_mul(40_503))
                .wrapping_mul(97);
            u16::try_from(mixed % 65_536).unwrap()
        })
        .collect();
    let mut rough = bare_project(100.0, 80.0, 6.0);
    rough.models.push(heightmap_model(
        gray16_png_base64(24, 24, &samples),
        24.0,
        24.0,
    ));
    place(
        &mut rough,
        "hills",
        Some("m2"),
        vec![rect(24.0, 24.0)],
        Transform::translate(20.0, 20.0),
        Some((3.0, 6.0)),
    );
    let surface = Surface::of_finish(&rough, &finish_of(&["hills"], "t2")).unwrap();
    let (sections, warning) = surface.sections(0.1).unwrap();
    assert!(warning.is_none());
    assert_approx_eq!(sections.cell_mm().unwrap(), 0.1, 1e-15);
    let fine = sections
        .at(4.5, 0.0, SectionBudget::at_most(usize::MAX))
        .unwrap();
    assert!(fine.warnings.is_empty());
    let fine_corners = corners(&fine.regions);
    assert!(
        fine_corners > 400,
        "{fine_corners} corners is no test of a budget"
    );

    let budget = fine_corners / 3;
    let coarse = sections
        .at(4.5, 0.0, SectionBudget::at_most(budget))
        .unwrap();
    let [warning] = &coarse.warnings[..] else {
        panic!("{:?}", coarse.warnings);
    };
    let Warning::SurfaceSamplingReduced {
        asked_mm, used_mm, ..
    } = warning
    else {
        panic!("{warning:?}");
    };
    assert_approx_eq!(*asked_mm, 0.1, 1e-15);
    assert!(
        *used_mm >= 0.2 - 1e-12 && *used_mm <= 6.4 + 1e-9,
        "{used_mm}"
    );
    assert!(
        corners(&coarse.regions) <= fine_corners / 2,
        "{} corners of {fine_corners}",
        corners(&coarse.regions)
    );
    // Coarser gives up no part of the model: every cell of the finer
    // grid that reaches the level is inside the coarser section.
    let grid = sections.grid.as_ref().unwrap();
    let mut reaching = 0;
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            if grid.z_mm(i, j).is_some_and(|z_mm| z_mm > 4.5 + 1e-5) {
                reaching += 1;
                let cell = grid.cell_rect(i, j);
                let middle = Point::new(
                    (cell.min.x + cell.max.x) / 2.0,
                    (cell.min.y + cell.max.y) / 2.0,
                );
                assert!(within(&coarse.regions, middle), "cell ({i}, {j})");
                assert!(within(&fine.regions, middle), "cell ({i}, {j})");
            }
        }
    }
    assert!(reaching > 1000, "{reaching}");
    assert!(perimeter_mm(&coarse.regions) > 0.0);

    // A picture has no mesh: what to do is said of the picture.
    let refused = sections
        .at(4.5, 0.0, SectionBudget::at_most(2))
        .unwrap_err();
    let CamError::SurfaceTooDense {
        vertices,
        budget: 2,
        ..
    } = refused
    else {
        panic!("{refused:?}");
    };
    assert_eq!(
        refused.to_string(),
        format!(
            "operation `o3` cannot cut at Z 4.500 mm: its model's outline there has {vertices} corners, over the limit of 2; smooth the picture or use one with fewer pixels, or cut a smaller part of it"
        )
    );
}

/// A grid of twice the cell is never below the grid it came from, so an
/// outline taken from it holds the finer grid's.
#[test]
fn a_coarser_grid_is_never_below_the_finer() {
    let cone = shapes::cone(15.0, 20.0, 48);
    let plan = cone.mesh().bounds().plan();
    let fine = HeightGrid::of_mesh(cone.mesh(), plan, 0.37).unwrap();
    let coarse = coarsened(&fine).unwrap();
    assert_approx_eq!(coarse.cell_mm(), 0.74, 1e-15);
    let mut with_height = 0;
    for j in 0..fine.ny() {
        for i in 0..fine.nx() {
            let Some(z_mm) = fine.z_mm(i, j) else {
                continue;
            };
            with_height += 1;
            let above = coarse.z_mm(i / 2, j / 2).unwrap();
            assert!(above >= z_mm, "cell ({i}, {j}): {above} under {z_mm}");
        }
    }
    assert!(with_height > 1000);
    // And no higher than its four cells.
    let (i, j) = coarse.cell_at(Point::new(0.1, 0.1)).unwrap();
    assert!(coarse.z_mm(i, j).unwrap() <= 20.0);
}

/// Upstream's `sliceDecimationTolerance`: a hundredth of the cutter's
/// radius, held between 0.002 and 0.02 mm.
#[test]
fn sections_are_thinned_by_a_hundredth_of_the_radius() {
    assert_approx_eq!(slice_decimation_tolerance_mm(1.0), 0.01, 1e-15);
    assert_approx_eq!(slice_decimation_tolerance_mm(0.1), 0.002, 1e-15);
    assert_approx_eq!(slice_decimation_tolerance_mm(3.175), 0.02, 1e-15);
    assert_eq!(ROUGH_SECTION_BUDGET, SectionBudget::at_most(50_000));
    assert_eq!(
        WATERLINE_SECTION_BUDGET,
        SectionBudget {
            exact: 12_000,
            most: 50_000
        }
    );
}

/// A ring of `count` points round a circle of `radius`, every other one
/// `ripple` farther out.
fn rippled_circle(count: u32, radius: f64, ripple: f64) -> Vec<Point> {
    (0..count)
        .map(|k| {
            let at_rad = TAU * f64::from(k) / f64::from(count);
            let r = radius + if k % 2 == 0 { 0.0 } else { ripple };
            Point::new(r * at_rad.cos(), r * at_rad.sin())
        })
        .collect()
}

/// How far `p` is from the closed outline `ring`.
fn distance_to_ring(ring: &[Point], p: Point) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| segment_distance_mm(p, *a, *b))
        .fold(f64::INFINITY, f64::min)
}

/// Upstream's `simplifyClosedRing`, by its contract: points in a
/// straight line are dropped at no cost, and the deviation it reports
/// is 0; a corner is never dropped; a ring it cannot thin comes back
/// with a deviation of exactly 0.
#[test]
fn thinning_drops_what_is_in_line_and_measures_the_rest() {
    // A square with a point in the middle of each side, and one a
    // thousandth off the line.
    let square = vec![
        Point::new(0.0, 0.0),
        Point::new(5.0, 0.0),
        Point::new(10.0, 0.0),
        Point::new(10.0, 5.0),
        Point::new(10.0, 10.0),
        Point::new(5.0, 10.0),
        Point::new(0.0, 10.0),
        Point::new(0.0, 5.0),
    ];
    let (thinned, deviation_mm) = simplify_closed_ring(&square, 0.01);
    assert_eq!(thinned.len(), 4);
    assert_approx_eq!(deviation_mm, 0.0, 1e-15);
    assert_approx_eq!(doubled_area(&thinned).abs(), 200.0, 1e-12);

    let mut nudged = square.clone();
    nudged[1] = Point::new(5.0, 0.001);
    let (thinned, deviation_mm) = simplify_closed_ring(&nudged, 0.01);
    assert_eq!(thinned.len(), 4);
    assert_approx_eq!(deviation_mm, 0.001, 1e-12);
    // Finer than the nudge: it is kept, and nothing was given up.
    let (kept, deviation_mm) = simplify_closed_ring(&nudged, 0.0005);
    assert_eq!(kept.len(), 5);
    assert_approx_eq!(deviation_mm, 0.0, 1e-15);

    // Nothing to thin, nothing to thin with, and too few points.
    let corners_only = [square[0], square[2], square[4], square[6]];
    assert_eq!(
        simplify_closed_ring(&corners_only, 0.01),
        (corners_only.to_vec(), 0.0)
    );
    assert_eq!(simplify_closed_ring(&square, 0.0), (square.clone(), 0.0));
    assert_eq!(
        simplify_closed_ring(&square, f64::NAN),
        (square.clone(), 0.0)
    );
    assert_eq!(
        simplify_closed_ring(&square[..3], 1.0),
        (square[..3].to_vec(), 0.0)
    );
    // A tolerance that would fold the ring flat leaves it as it was.
    let sliver = [
        Point::new(0.0, 0.0),
        Point::new(5.0, 0.01),
        Point::new(10.0, 0.0),
        Point::new(5.0, -0.01),
    ];
    assert_eq!(simplify_closed_ring(&sliver, 1.0), (sliver.to_vec(), 0.0));
}

proptest! {
    /// The contract a reader that must stay clear of the model relies
    /// on: after thinning within a tolerance, every point of the ring
    /// is within the reported deviation of the thinned ring, and the
    /// deviation is no more than the tolerance. So the thinned ring
    /// grown by the deviation holds the ring.
    #[test]
    fn a_thinned_ring_is_within_its_deviation_of_the_ring(
        count in 8..200_u32,
        radius in 1.0..40.0_f64,
        ripple in 0.0..0.3_f64,
        tolerance in 0.001..0.5_f64,
    ) {
        let ring = rippled_circle(count, radius, ripple);
        let (thinned, deviation_mm) = simplify_closed_ring(&ring, tolerance);
        prop_assert!(deviation_mm <= tolerance, "{deviation_mm} over {tolerance}");
        prop_assert!(thinned.len() >= 3 && thinned.len() <= ring.len());
        for p in &ring {
            let off_mm = distance_to_ring(&thinned, *p);
            prop_assert!(
                off_mm <= deviation_mm + 1e-9,
                "{p:?} is {off_mm} from the thinned ring, over the {deviation_mm} reported"
            );
        }
        // It still goes the same way round, and no point moved farther
        // than the deviation, so the area changed by no more than the
        // ring's length times it.
        let (before, after) = (doubled_area(&ring), doubled_area(&thinned));
        prop_assert!(before * after > 0.0);
        let length_mm: f64 = ring
            .iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(a, b)| a.distance_to(*b))
            .sum();
        let changed = (before - after).abs() / 2.0;
        prop_assert!(changed <= length_mm * deviation_mm + PI * deviation_mm * deviation_mm + 1e-9);
    }
}

// A contour heightmap's dense levels (2026-12-11).

/// A wandering outline of `count` points round (50, 50), as a traced
/// map's fitted curves are flattened: every side a few thousandths of a
/// millimetre long and turning a little at every corner.
fn wandering(count: u32) -> Vec<Point> {
    (0..count)
        .map(|k| {
            let at_rad = TAU * f64::from(k) / f64::from(count);
            let r = 30.0 + 1.5 * (7.0 * at_rad).sin() + 0.3 * (61.0 * at_rad).sin();
            Point::new(50.0 + r * at_rad.cos(), 50.0 + r * at_rad.sin())
        })
        .collect()
}

/// A contour heightmap's target, placed: the area inside `outline` 10
/// mm high over a 100 mm square at 0, and the rest of it at 0.
fn contour_target(outline: &[Point]) -> Target {
    let island = filled(&[outline.to_vec()]);
    let terraces =
        dc_geometry::terrace::Terraces::new(&[(island.clone(), 10.0)], &island, 0.0).unwrap();
    Target {
        instance: "i1".into(),
        outline: island,
        z_bottom_mm: 0.0,
        z_top_mm: 10.0,
        placed: Placed::Contour(terraces),
    }
}

/// The sections of `targets` for operation `op`, over the 100 mm square.
fn contour_sections<'s>(op: &'s OperationId, targets: &'s [Target]) -> Sections<'s> {
    Sections {
        op,
        targets,
        grid: None,
        rim: false,
        asked_cell_mm: 0.1,
        area: Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(100.0, 100.0),
        },
    }
}

/// The exact section of a contour target at `z_mm`: its regions above
/// the hair the section is taken at, as `Terraces` gives them.
fn exact_section(target: &Target, z_mm: f64) -> Vec<Region> {
    let Placed::Contour(terraces) = &target.placed else {
        panic!("a contour target");
    };
    terraces.section_above(
        z_mm + hair_mm(target.z_bottom_mm, target.z_top_mm),
        Rect {
            min: Point::new(0.0, 0.0),
            max: Point::new(100.0, 100.0),
        },
    )
}

/// The maintainer's report (2026-12-11): a Waterline was refused on a
/// layered map, a level's outline 18,248 corners against a limit of
/// 12,000, most of them chords of the drawing's fitted curves. Over
/// that many corners a contour heightmap's section is thinned within
/// the Waterline's 0.005 mm, which its rings' stand-off already allows
/// for: the section comes back far within the limit, no farther than
/// the deviation it reports from the exact one either way, and a ring
/// grown from it by a 1/8 in cutter's radius and stand-off is as long
/// as the exact one's within 0.5 %.
#[test]
fn a_dense_contour_level_is_thinned_within_the_waterlines_tolerance() {
    let op: OperationId = "o3".into();
    let targets = [contour_target(&wandering(24_000))];
    let sections = contour_sections(&op, &targets);
    let exact = exact_section(&targets[0], 5.0);
    assert!(corners(&exact) > 12_000, "{}", corners(&exact));

    let section = sections.at(5.0, 0.005, WATERLINE_SECTION_BUDGET).unwrap();
    assert!(
        corners(&section.regions) < 3_000,
        "{} corners",
        corners(&section.regions)
    );
    assert!(
        section.deviation_mm > 0.0 && section.deviation_mm <= 0.005,
        "{}",
        section.deviation_mm
    );
    let near_mm = section.deviation_mm + 1e-4;
    let outside_exact = difference(
        &section.regions,
        &crate::surface::boundary::grown(&exact, near_mm),
        1e-6,
    );
    let outside_thinned = difference(
        &exact,
        &crate::surface::boundary::grown(&section.regions, near_mm),
        1e-6,
    );
    assert!(
        area_mm2(&outside_exact) < 1e-6,
        "{}",
        area_mm2(&outside_exact)
    );
    assert!(
        area_mm2(&outside_thinned) < 1e-6,
        "{}",
        area_mm2(&outside_thinned)
    );
    let ring_mm = 3.175 / 2.0 + 0.0676;
    let thinned_ring = perimeter_mm(&crate::surface::boundary::grown(&section.regions, ring_mm));
    let exact_ring = perimeter_mm(&crate::surface::boundary::grown(&exact, ring_mm));
    assert!(
        (thinned_ring - exact_ring).abs() <= 0.005 * exact_ring,
        "{thinned_ring} against {exact_ring}"
    );
}

/// Within the limit a contour heightmap's section is exactly its
/// regions, as before: Waterlines of models under 12,000 corners a
/// level do not move.
#[test]
fn a_contour_level_within_the_limit_is_exact() {
    let op: OperationId = "o3".into();
    let targets = [contour_target(&wandering(6_000))];
    let sections = contour_sections(&op, &targets);
    let exact = exact_section(&targets[0], 5.0);
    assert!(corners(&exact) > 5_000 && corners(&exact) < 12_000);
    let section = sections.at(5.0, 0.005, WATERLINE_SECTION_BUDGET).unwrap();
    assert_eq!(section.regions, exact);
    assert_approx_eq!(section.deviation_mm, 0.0, 1e-15);
}

/// A contour heightmap's level that thinning cannot bring within the
/// limit, its corners each 0.05 mm off the line, is refused with what
/// to do about a drawing: there is no mesh to reduce.
#[test]
fn a_contour_level_too_dense_to_thin_names_the_drawing() {
    let op: OperationId = "o3".into();
    let jagged: Vec<Point> = rippled_circle(60_000, 40.0, 0.05)
        .into_iter()
        .map(|p| Point::new(p.x + 50.0, p.y + 50.0))
        .collect();
    let targets = [contour_target(&jagged)];
    let sections = contour_sections(&op, &targets);
    let refused = sections
        .at(5.0, 0.005, WATERLINE_SECTION_BUDGET)
        .unwrap_err();
    let CamError::SurfaceTooDense {
        vertices, budget, ..
    } = refused
    else {
        panic!("{refused:?}");
    };
    assert!(vertices > budget, "{vertices}");
    assert_eq!(
        refused.to_string(),
        format!(
            "operation `o3` cannot cut at Z 5.000 mm: its model's outline there has {vertices} corners, over the limit of {budget}; simplify the drawing's curves in the program that drew it, or carve a smaller part of it with the boundary Inside shapes"
        )
    );
}
