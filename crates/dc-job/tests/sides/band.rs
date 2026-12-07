// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The edge line of a model with an upright wall at its outline, through
//! the pipeline: the band rule, the maintainer's decision of 2026-12-07
//! (`docs/specs/phase-7/two-sided.md`, capability 162 and open question
//! 11; `docs/specs/phase-7/two-sided-design.md`, open question 7).
//!
//! Where a wall stands at a model's outline the mesh reaches a band of
//! heights there, not a line. The edge line, where the top side stops and
//! the bottom side takes over, is the middle of the stock's thickness
//! wherever the wall crosses it, and the end of the wall nearest that
//! middle where the wall is wholly above or below it: `clamp(T / 2,
//! lowest, highest)`. Mid-stock makes the deeper of the two sides' cuts
//! as shallow as it can be.
//!
//! The model here is a block 20 × 20 mm in plan, its outline a wall all
//! round, in a stock 60 × 60 × 26 mm, so the middle of the stock is
//! 13 mm above the bed; placed so its wall crosses the middle, stands
//! wholly above it and lies wholly below it. Each with the two-sided
//! fixture's rough and finish a side, to the model's edge with *Past the
//! edge line* 0 (the finish a Waterline, which comes down to the foot of
//! a wall), and four model tabs 6 mm wide and 6 mm thick, one at the
//! middle of each side.

use dc_gcode::parse::MotionKind;
use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Point3, Polyline, Transform, Vertex};
use dc_job::{EstimateConfig, ProgramSplit};
use dc_project::test_support::{sample_model_tab, two_sided_project};
use dc_project::{
    Face, FinishStrategy, Flip, MeshData, MeshModel, ModelShape, Operation, OriginZ,
    PostProcessorRef, Project, Sides, Stock, Turn,
};
use std::sync::Arc;

use super::programs::{sides_of, written};
use crate::common::DATE;

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];
const POSTS: [&str; 6] = ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"];

/// The stock's thickness, mm; its middle is half of it.
const T: f64 = 26.0;
/// The block's centre in plan and its half width, mm.
const CENTRE: Point = Point::new(30.0, 30.0);
const HALF_MM: f64 = 10.0;

/// What rounding to a thousandth of a millimetre may move a written
/// height by, and the arithmetic.
const WRITTEN_MM: f64 = 0.0005 + 1e-6;

/// A place of the block in the stock: its name, its bottom and top above
/// the bed, the edge line the band rule gives, and the middle of its
/// wall, the rule it replaced.
struct Case {
    name: &'static str,
    bottom_mm: f64,
    top_mm: f64,
    edge_mm: f64,
    middle_of_wall_mm: f64,
}

/// The wall across the middle (8 to 24 mm: 13 mm, the middle), wholly
/// above it (15 to 24 mm: 15 mm, its foot) and wholly below it (2 to
/// 10 mm: 10 mm, its top).
const CASES: [Case; 3] = [
    Case {
        name: "across the middle",
        bottom_mm: 8.0,
        top_mm: 24.0,
        edge_mm: 13.0,
        middle_of_wall_mm: 16.0,
    },
    Case {
        name: "above the middle",
        bottom_mm: 15.0,
        top_mm: 24.0,
        edge_mm: 15.0,
        middle_of_wall_mm: 19.5,
    },
    Case {
        name: "below the middle",
        bottom_mm: 2.0,
        top_mm: 10.0,
        edge_mm: 10.0,
        middle_of_wall_mm: 6.0,
    },
];

/// How far `p` of project space is outside the block's outline, mm;
/// below 0 inside it.
fn beyond_mm(p: Point) -> f64 {
    let (dx, dy) = (
        (p.x - CENTRE.x).abs() - HALF_MM,
        (p.y - CENTRE.y).abs() - HALF_MM,
    );
    if dx > 0.0 && dy > 0.0 {
        dx.hypot(dy)
    } else {
        dx.max(dy)
    }
}

/// The two-sided fixture with the block of `case` for its model, turned
/// over by `flip`, Z zero at `zero`: the fixture's rough and finish on
/// each side to the model's edge, 0 past it, the finish a Waterline; and
/// four model tabs, one at the middle of each side of the block. No
/// alignment hole.
fn walled(case: &Case, flip: Flip, zero: OriginZ) -> Project {
    let mut project = two_sided_project();
    project.stock = Stock {
        width_mm: 60.0,
        height_mm: 60.0,
        thickness_mm: Some(T),
        sides: Sides::Two { flip },
    };
    project.origin.z = zero;
    let height_mm = case.top_mm - case.bottom_mm;
    let mesh = shapes::block(
        Point3::new(-HALF_MM, -HALF_MM, 0.0),
        Point3::new(HALF_MM, HALF_MM, height_mm),
    );
    #[allow(clippy::cast_possible_truncation, reason = "a model stores f32")]
    let positions: Vec<[f32; 3]> = mesh
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let model = project.models.first_mut().expect("the fixture's model");
    let ModelShape::Mesh(was) = &model.shape else {
        panic!("the fixture's model is a mesh");
    };
    model.shape = ModelShape::Mesh(MeshModel {
        data: Arc::new(MeshData::from_buffers(&positions, mesh.triangles())),
        ..was.clone()
    });
    project.instances.truncate(1);
    let instance = project.instances.first_mut().expect("the model's instance");
    instance.transform = Transform::translate(CENTRE.x, CENTRE.y);
    instance.z_bottom_mm = Some(case.bottom_mm);
    instance.z_top_mm = Some(case.top_mm);
    let of = instance.definition.clone();
    let definition = project
        .definitions
        .get_mut(&of)
        .expect("the model's definition");
    definition.profiles = vec![Polyline::new(
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .iter()
            .map(|(x, y)| Vertex::line(x * HALF_MM, y * HALF_MM))
            .collect(),
        true,
    )];
    project.definitions.retain(|id, _| *id == of);
    project.model_tabs = vec![
        sample_model_tab("tab1", HALF_MM, 0.0),
        sample_model_tab("tab2", 0.0, HALF_MM),
        sample_model_tab("tab3", -HALF_MM, 0.0),
        sample_model_tab("tab4", 0.0, -HALF_MM),
    ];
    project.operations.retain(|op| op.id().as_str() != "o1");
    for op in &mut project.operations {
        match op {
            Operation::SurfaceRough(rough) => rough.past_edge_mm = 0.0,
            Operation::SurfaceFinish(finish) => {
                finish.past_edge_mm = 0.0;
                finish.strategy = FinishStrategy::Waterline;
                finish.step_down_mm = Some(1.0);
                finish.adaptive = true;
            }
            _ => {}
        }
    }
    project
}

/// The finish of `face` as that side's view has it, and the view.
fn finish_surface(project: &Project, face: Face) -> dc_cam::surface::Surface {
    let view = project.on_side(face).unwrap();
    let finish = view
        .operations
        .iter()
        .find_map(|op| match op {
            Operation::SurfaceFinish(finish) => Some(finish.clone()),
            _ => None,
        })
        .expect("the view's finish");
    dc_cam::surface::Surface::of_finish(&view, &finish).unwrap()
}

/// The band rule on the surfaces both sides are cut from, which every
/// reader of the edge line has it from (the generators, the safety pass,
/// the never-loose check, the simulation's design). For the wall across
/// the middle, above it and below it, both flips and both Z zeros: all
/// round the block the top side's edge line is the rule's plane within
/// 10⁻⁶ mm, and the bottom side's view reads the same plane of the stock,
/// its thickness less the top's, within 10⁻⁹ mm; the deeper of the two
/// sides' cuts round the block is shallower than with the middle of the
/// wall; and a model tab stands half its thickness above and below the
/// plane from both faces, within the stock, not cut short by it.
#[test]
fn the_edge_of_a_wall_is_mid_stock_or_the_end_nearest_it_from_both_faces() {
    for case in &CASES {
        let deepest = |e_mm: f64| (T - e_mm).max(e_mm);
        assert!(
            deepest(case.edge_mm) < deepest(case.middle_of_wall_mm),
            "{}",
            case.name
        );
        for flip in FLIPS {
            for zero in [OriginZ::StockTop, OriginZ::StockBottom] {
                let what = format!("{}, {flip:?}, {zero:?}", case.name);
                let project = walled(case, flip, zero);
                let validation = dc_job::validation(&project);
                assert!(!validation.has_errors(), "{what}: {:?}", validation.errors);
                let turn = Turn::of(&project).unwrap();
                let (top, bottom) = (
                    finish_surface(&project, Face::Top),
                    finish_surface(&project, Face::Bottom),
                );
                for k in 0..48 {
                    let a = f64::from(k) * std::f64::consts::TAU / 48.0;
                    let p = Point::new(CENTRE.x + 17.0 * a.cos(), CENTRE.y + 17.0 * a.sin());
                    let e_top = top.edge_at(p).expect("an edge line beside the block");
                    let e_bottom = bottom
                        .edge_at(turn.point(p))
                        .expect("an edge line beside the block, from below");
                    assert!(
                        (e_top - case.edge_mm).abs() <= 1e-6,
                        "{what} at {p:?}: the edge line is read at {e_top}"
                    );
                    assert!(
                        (e_bottom - turn.z_mm(e_top)).abs() <= 1e-9,
                        "{what} at {p:?}: {e_top} from the top, {e_bottom} from the bottom"
                    );
                }
                // Over a tab's core, a millimetre out from the middle of
                // the block's +X side: its top from each face.
                let core = Point::new(CENTRE.x + HALF_MM + 1.0, CENTRE.y);
                let (top_of_tab, under_tab) = (
                    top.floor_at(core),
                    turn.z_mm(bottom.floor_at(turn.point(core))),
                );
                assert!(
                    (top_of_tab - (case.edge_mm + 3.0)).abs() <= 1e-6
                        && (under_tab - (case.edge_mm - 3.0)).abs() <= 1e-6,
                    "{what}: the tab stands from {under_tab} to {top_of_tab}"
                );
                assert!(under_tab >= 0.0 && top_of_tab <= T, "{what}");
            }
        }
    }
}

/// The band rule on the written programs, for the wall across the
/// middle, above it and below it, both flips, both Z zeros. The project
/// with its four tabs builds with no error. Read back in each side's own
/// frame and brought to project space, each side's deepest cutting move
/// outside the block's outline is the rule's plane (within the rounding
/// of what is written): the two sides meet there; the deeper of the two
/// cuts is no deeper than with the middle of the wall; and no cutting
/// move puts the tool's tip into the block from either face. The same
/// runs emitted for each of six post-processors pass the safety pass and
/// write both sides. The same project with no tab is the loose part's
/// error.
#[test]
fn a_walled_part_is_cut_to_the_bands_plane_held_and_exported() {
    for case in &CASES {
        for flip in FLIPS {
            let what = format!("{}, {flip:?}", case.name);
            let project = walled(case, flip, OriginZ::StockTop);
            let (_, _, generated) = sides_of(&project, ProgramSplit::ProjectDefault);
            for zero in [OriginZ::StockTop, OriginZ::StockBottom] {
                let mut zeroed = project.clone();
                zeroed.origin.z = zero;
                let what = format!("{what}, {zero:?}");
                let finished = dc_job::finish(
                    &zeroed,
                    &generated,
                    ProgramSplit::ProjectDefault,
                    DATE,
                    &EstimateConfig::default(),
                );
                assert!(
                    !finished.findings.has_errors(),
                    "{what}: {:?}",
                    finished.findings.errors
                );
                let turn = Turn::of(&zeroed).unwrap();
                let mut deepest = [f64::INFINITY; 2];
                for (side, face) in [(0, Face::Top), (1, Face::Bottom)] {
                    let view = zeroed.on_side(face).unwrap();
                    let programs: Vec<_> = finished
                        .programs
                        .iter()
                        .filter(|p| p.program.face == Some(face))
                        .collect();
                    assert!(!programs.is_empty(), "{what}: the {} side", face.as_str());
                    for summary in programs {
                        for (kind, to, _) in written(&view, &summary.program) {
                            if kind != MotionKind::Linear || to.z >= T - 1e-9 {
                                continue;
                            }
                            // In project space: the bottom side's moves
                            // turned back.
                            let back = match face {
                                Face::Top => to,
                                Face::Bottom => turn.point3(to),
                            };
                            let beyond = beyond_mm(back.xy());
                            if beyond > 0.05 {
                                // The depth from the face that is up.
                                deepest[side] = deepest[side].min(to.z);
                            } else if beyond < -0.01 {
                                match face {
                                    Face::Top => assert!(
                                        back.z >= case.top_mm - WRITTEN_MM,
                                        "{what}: {back:?} is in the block from the top"
                                    ),
                                    Face::Bottom => assert!(
                                        back.z <= case.bottom_mm + WRITTEN_MM,
                                        "{what}: {back:?} is in the block from the bottom"
                                    ),
                                }
                            }
                        }
                    }
                }
                // Each side's lowest outside the outline, as project Z.
                let (from_top, from_bottom) = (deepest[0], turn.z_mm(deepest[1]));
                println!(
                    "measured: {what}: the top stops at {from_top:.4}, the bottom at \
                     {from_bottom:.4}; the rule's plane is {}",
                    case.edge_mm
                );
                for (side, at_mm) in [("top", from_top), ("bottom", from_bottom)] {
                    assert!(
                        (at_mm - case.edge_mm).abs() <= WRITTEN_MM + 1e-6,
                        "{what}: the {side} side stops at {at_mm}, not {}",
                        case.edge_mm
                    );
                }
                let deeper_mm = (T - from_top).max(from_bottom);
                let was_mm = (T - case.middle_of_wall_mm).max(case.middle_of_wall_mm);
                assert!(
                    deeper_mm <= was_mm,
                    "{what}: {deeper_mm} deep, against {was_mm}"
                );
            }
            for post in POSTS {
                let mut posted = project.clone();
                posted.post_processor = PostProcessorRef::latest(post).unwrap();
                let finished = dc_job::finish(
                    &posted,
                    &generated,
                    ProgramSplit::ProjectDefault,
                    DATE,
                    &EstimateConfig::default(),
                );
                assert!(
                    !finished.findings.has_errors(),
                    "{what}, {post}: {:?}",
                    finished.findings.errors
                );
                for face in [Face::Top, Face::Bottom] {
                    assert!(
                        finished
                            .programs
                            .iter()
                            .any(|p| p.program.face == Some(face)),
                        "{what}, {post}: no {} program",
                        face.as_str()
                    );
                }
            }
            let mut loose = project.clone();
            loose.model_tabs.clear();
            let findings = dc_job::project_checks(&loose, &generated);
            assert!(
                findings
                    .errors
                    .iter()
                    .any(|f| f.message.contains("loose: add tabs round it")),
                "{what}: {:?}",
                findings.errors
            );
        }
    }
}
