// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Surfaces from below, through the pipeline
//! (`docs/specs/phase-7/two-sided-design.md`, "Test plan → Surfaces from
//! below (slice 28)"; functional capabilities 161 and 162, acceptance
//! 199 and 204; S23, S24 and S28).
//!
//! The fixture is acceptance 199's ball in its block: a ball of 10 mm in
//! the middle of 60 × 60 × 26 mm, its equator, its edge line, at 13 mm,
//! with a Surface Rough and a Surface Finish on each side, to the
//! model's edge. It has the fixture's four tabs where the sides meet,
//! and none where a band is left; the committed two-sided fixture, a
//! ball of six corners with four tabs, is the tabs' (slice 29). What
//! holds a part is slice 30's to say (`held.rs`). Every claim is made
//! of the written programs, read back.

use dc_gcode::parse::MotionKind;
use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Point3, Polyline, Vertex};
use dc_job::ProgramSplit;
use dc_project::test_support::two_sided_project;
use dc_project::{
    Face, Flip, MeshData, MeshModel, ModelShape, Operation, OperationId, Project, Sides, Turn,
};
use std::sync::Arc;

use super::programs::{sides_of, written};
use crate::common::DATE;

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

/// The stock's thickness, the ball's centre and its radius, mm.
const T: f64 = 26.0;
const CENTRE: Point3 = Point3 {
    x: 30.0,
    y: 30.0,
    z: 13.0,
};
const RADIUS_MM: f64 = 10.0;

/// What rounding to a thousandth of a millimetre may move a written
/// height by, and the arithmetic.
const WRITTEN_MM: f64 = 0.0005 + 1e-6;

/// How far the edge line read from the mesh may be from the equator,
/// mm (`dc_cam`'s `surface::tests::sides::EDGE_READ_MM`).
const EDGE_READ_MM: f64 = 0.02;

/// The two-sided fixture with its ball the ball in its block (48
/// sectors, 24 bands) and no alignment hole: `o2` and `o3`
/// rough and finish the top, `o4` and `o5` the bottom, each to the
/// model's edge and `past_edge_mm` past the edge line.
fn ball_in_block(flip: Flip, past_edge_mm: f64) -> Project {
    let mut project = two_sided_project();
    project.stock.sides = Sides::Two { flip };
    let (ball, _) = shapes::ball_in_block();
    #[allow(clippy::cast_possible_truncation, reason = "a model stores f32")]
    let positions: Vec<[f32; 3]> = ball
        .mesh()
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    let ModelShape::Mesh(mesh) = &project.models[0].shape else {
        panic!("the fixture's model is a mesh");
    };
    project.models[0].shape = ModelShape::Mesh(MeshModel {
        data: Arc::new(MeshData::from_buffers(&positions, ball.mesh().triangles())),
        ..mesh.clone()
    });
    // The ball's own numbers are the project's: it is placed by nothing.
    let outline = Polyline::new(
        ball.outline()
            .iter()
            .map(|p| Vertex::line(p.x, p.y))
            .collect(),
        true,
    );
    project.instances.truncate(1);
    project.instances[0].transform = dc_geometry::Transform::IDENTITY;
    let definition = project
        .definitions
        .get_mut(&project.instances[0].definition)
        .expect("the ball's definition");
    definition.profiles = vec![outline];
    project
        .definitions
        .retain(|id, _| *id == project.instances[0].definition);
    // A part with no tab and no skin is refused (S29, slice 30): the
    // sides that meet or pass each other keep the fixture's four tabs,
    // which stand at the ball's outline where the fixture's points are
    // nearest it; a band left between the sides holds the ball with none.
    if past_edge_mm < 0.0 {
        project.model_tabs.clear();
    }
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

/// How far `p` is outside the ball's outline, a polygon of 48 sides
/// inside its circle.
fn beyond_mm(p: Point) -> f64 {
    p.distance_to(Point::new(CENTRE.x, CENTRE.y)) - RADIUS_MM
}

/// Acceptance 199 and 204, S23, S24 and S28, on the written programs.
/// The ball in its block, both flips, both splits, with 0, 1 mm and
/// −1 mm past the edge line: the build has no error; every program is
/// of one side and says so; the top's are written first. Read back,
/// each side's cutting moves are held in that side's frame:
///
/// - none ends inside the exact ball (the tool's tip is never under
///   the ball's face as that side sees it), and none below the bed;
/// - outside the ball's outline none ends lower than the edge line
///   less *Past the edge line*: 13 mm above the bed from either side,
///   so with 0 neither side crosses the equator, with 1 mm the two
///   overlap by 2 mm and with −1 mm a band of 2 mm is left;
/// - and each side's finish does come down to where it stops.
///
/// The bottom's moves, turned back into project space, are under the
/// ball: its underside is what they cut.
#[test]
fn the_ball_is_cut_to_its_equator_from_both_sides() {
    for flip in FLIPS {
        for past_edge_mm in [0.0, 1.0, -1.0] {
            let project = ball_in_block(flip, past_edge_mm);
            let validation = dc_job::validation(&project);
            assert!(!validation.has_errors(), "{:?}", validation.errors);
            let turn = Turn::of(&project).unwrap();
            for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
                let case = format!("{flip:?}, {past_edge_mm} past, {split:?}");
                let (top, bottom, generated) = sides_of(&project, split);
                assert_eq!(generated.len(), 4, "{case}");
                assert!(!top.is_empty() && !bottom.is_empty(), "{case}");
                // A side's stop, in its own frame: the equator is 13 mm
                // from either face.
                let stops_mm = CENTRE.z - past_edge_mm;
                let mut lowest = [f64::INFINITY; 2];
                for (side, face, programs) in [(0, Face::Top, &top), (1, Face::Bottom, &bottom)] {
                    let view = project.on_side(face).unwrap();
                    let mut cutting = 0;
                    for program in programs {
                        assert_eq!(program.face, Some(face), "{case}");
                        assert!(
                            program.text.contains(match face {
                                Face::Top => "Side 1 of 2: top",
                                Face::Bottom => "Side 2 of 2: bottom",
                            }),
                            "{case}"
                        );
                        for (kind, to, _) in written(&view, program) {
                            if kind != MotionKind::Linear || to.z >= T - 1e-9 {
                                continue;
                            }
                            cutting += 1;
                            assert!(to.z >= -WRITTEN_MM, "{case}: {to:?} is under the bed");
                            // The ball is the same from either side: a
                            // point of the view is `r` from its axis.
                            let r_mm = to.xy().distance_to(Point::new(
                                match (face, flip) {
                                    (Face::Bottom, Flip::LeftToRight) => 60.0 - CENTRE.x,
                                    _ => CENTRE.x,
                                },
                                match (face, flip) {
                                    (Face::Bottom, Flip::FrontToBack) => 60.0 - CENTRE.y,
                                    _ => CENTRE.y,
                                },
                            ));
                            if r_mm < RADIUS_MM {
                                let face_mm =
                                    CENTRE.z + (RADIUS_MM * RADIUS_MM - r_mm * r_mm).sqrt();
                                // The mesh is inside the true ball by its
                                // facets' sag: 0.021 mm round and 0.021
                                // mm over, at 7.5° a facet.
                                assert!(
                                    to.z >= face_mm - 0.045 - WRITTEN_MM,
                                    "{case}, the {} side: {to:?} is in the ball, whose face is at {face_mm}",
                                    face.as_str()
                                );
                            } else if r_mm > RADIUS_MM + 0.01 {
                                assert!(
                                    to.z >= stops_mm - EDGE_READ_MM - WRITTEN_MM,
                                    "{case}, the {} side: {to:?} is past where it stops, {stops_mm}",
                                    face.as_str()
                                );
                                lowest[side] = lowest[side].min(to.z);
                            }
                            // In project space the bottom's cut is under
                            // the ball's underside, the top's over its
                            // top.
                            let back = match face {
                                Face::Top => to,
                                Face::Bottom => turn.point3(to),
                            };
                            assert!(beyond_mm(back.xy()).is_finite());
                            if beyond_mm(back.xy()) < -0.5 {
                                match face {
                                    Face::Top => assert!(back.z > CENTRE.z, "{case}: {back:?}"),
                                    Face::Bottom => assert!(back.z < CENTRE.z, "{case}: {back:?}"),
                                }
                            }
                        }
                    }
                    assert!(cutting > 500, "{case}: {cutting} cutting moves");
                }
                // Each side comes down to where it stops, and so the web
                // between the two is what the two settings say. Past the
                // line a ball is beside the equator as beside a wall,
                // and at the bottom only where its centre is far enough
                // out: within 0.3 mm of it, as a Parallel pass falls.
                let web_mm = lowest[0] + lowest[1] - T;
                let short_mm = if past_edge_mm > 0.0 { 0.6 } else { 0.0 };
                let tolerance_mm = 2.0 * (EDGE_READ_MM + WRITTEN_MM);
                assert!(
                    web_mm >= -2.0 * past_edge_mm - tolerance_mm
                        && web_mm <= -2.0 * past_edge_mm + short_mm + tolerance_mm,
                    "{case}: the two sides are {web_mm} mm apart at the edge line"
                );
            }
        }
    }
}

/// Cleared stock is counted a side (design, "Across the faces"): a
/// rough of the top clears nothing for a finish of the bottom, which is
/// told that no rough before it cuts its model, as it is with no rough
/// at all; with its own side's rough before it, it is told nothing. In
/// either case the top's finish, after the top's rough, is told
/// nothing.
#[test]
fn a_top_rough_clears_nothing_for_a_bottom_finish() {
    let said = |project: &Project, id: &str| -> Vec<String> {
        let built = dc_job::build(project, ProgramSplit::ProjectDefault, DATE);
        assert!(!built.findings.has_errors(), "{:?}", built.findings.errors);
        built
            .findings
            .warnings
            .iter()
            .filter(|f| {
                f.code.as_deref() == Some("surface_finish_outside_rough")
                    && f.op == Some(OperationId::new(id))
            })
            .map(|f| f.message.clone())
            .collect()
    };
    for flip in FLIPS {
        let both = ball_in_block(flip, 0.0);
        assert_eq!(said(&both, "o3"), [] as [String; 0], "{flip:?}");
        assert_eq!(said(&both, "o5"), [] as [String; 0], "{flip:?}");

        let mut no_bottom_rough = both.clone();
        no_bottom_rough
            .operations
            .retain(|op| op.id().as_str() != "o4");
        assert_eq!(said(&no_bottom_rough, "o3"), [] as [String; 0], "{flip:?}");
        let [told] = &said(&no_bottom_rough, "o5")[..] else {
            panic!("{flip:?}: {:?}", said(&no_bottom_rough, "o5"));
        };
        assert!(
            told.contains("no Surface Rough before it cuts its models"),
            "{told}"
        );
    }
}

/// Acceptance 200 and 204 through the pipeline, and S23 on a tab: the
/// committed two-sided fixture (`two-sided.dcv`: a ball of six corners
/// with four tabs 6 mm wide and 6 mm thick, a Drill through four
/// alignment holes, a rough and a finish a side) is what
/// `two_sided_project` builds, validates with no error, and exports on
/// all six post-processors (two of them in both splits): no operation
/// has an error,
/// both sides have programs, and each has passed the whole safety pass
/// against its own side's view. Read back, each side in its own frame
/// (the fixture and its tabs are their own mirror image, either way
/// up), no cutting move ends with the tool's tip inside a tab's body
/// under the tab's top, 3 mm above the middle of the stock; each side's
/// surface operations ride over every tab and cut down beside it.
///
/// The tab's body, by hand: the ball's outline is the square on its
/// corner through (30 ± 10, 30) and (30, 30 ± 10); each tab stands at
/// the middle of a side, 7.07 mm from the centre, a bar 3 mm either
/// way along the side and outward from it.
#[test]
fn the_two_sided_fixture_exports_with_its_tabs_standing() {
    const POSTS: [&str; 6] = ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"];
    const TOP_MM: f64 = T / 2.0 + 3.0;
    let committed = crate::common::load_dcv(
        &crate::common::repo_root().join("crates/dc-project/tests/fixtures/dcv/v33/two-sided.dcv"),
    );
    assert_eq!(committed, two_sided_project());
    assert_eq!(committed.model_tabs.len(), 4);
    let validation = dc_job::validation(&committed);
    assert!(!validation.has_errors(), "{:?}", validation.errors);
    // How far a point of either view is into a tab's body, seen from
    // above: the fixture is the same seen from either face.
    let into_mm = |p: Point| {
        let (dx, dy) = ((p.x - 30.0).abs(), (p.y - 30.0).abs());
        let outward_mm = (dx + dy) / std::f64::consts::SQRT_2 - 50.0_f64.sqrt();
        let across_mm = (dx - dy).abs() / std::f64::consts::SQRT_2;
        // To 12 mm out, past every surface operation's reach: the
        // alignment holes are farther out along the same lines, and
        // the Drill goes through them.
        outward_mm.min(3.0 - across_mm).min(12.0 - outward_mm)
    };
    for post in POSTS {
        let mut project = committed.clone();
        project.post_processor = dc_project::PostProcessorRef::latest(post).unwrap();
        for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
            // A program a tool on two of the six: the split changes
            // which file a move is in, not the move.
            if split == ProgramSplit::ProgramPerTool && !matches!(post, "grblhal" | "generic") {
                continue;
            }
            let case = format!("{post}, {split:?}");
            let (top, bottom, generated) = sides_of(&project, split);
            assert_eq!(generated.len(), 5, "{case}");
            assert!(!top.is_empty() && !bottom.is_empty(), "{case}");
            for (face, programs) in [(Face::Top, &top), (Face::Bottom, &bottom)] {
                let view = project.on_side(face).unwrap();
                let (mut over, mut beside) = (0, 0);
                for program in programs {
                    for (kind, to, _) in written(&view, program) {
                        if kind != MotionKind::Linear || to.z >= T - 1e-9 {
                            continue;
                        }
                        let into_mm = into_mm(to.xy());
                        if into_mm > 0.01 {
                            over += 1;
                            assert!(
                                to.z >= TOP_MM - WRITTEN_MM,
                                "{case}, the {} side: the tip at {to:?} is in a tab, under its top at {TOP_MM}",
                                face.as_str()
                            );
                        } else if into_mm > -8.0 && to.z < TOP_MM - 1.0 {
                            beside += 1;
                        }
                    }
                }
                assert!(
                    over >= 20 && beside >= 20,
                    "{case}, the {} side: {over} ends over a tab and {beside} beside one",
                    face.as_str()
                );
            }
        }
    }
}
