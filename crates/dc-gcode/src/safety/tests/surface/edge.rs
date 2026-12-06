// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The safety pass on the boundary *To the model's edge* (the
//! maintainer's decision of 2026-12-06; functional capability 145, S23
//! to S25): outside the models' outline the surface continues at the
//! height of their rim, and the pass, which makes the surface again
//! from the project, holds a written program to it there. Nothing in
//! the pass knows the boundary: it reads the same
//! [`Surface`](dc_cam::surface::Surface) the generators read.
//!
//! The fixtures stand a ball (widest at its equator, 10 mm up) and a
//! block with upright sides (12 mm high) on the bottom of 20 mm stock,
//! which is where a cut round a model's foot would go through. The
//! parent module's list holds them, so every test there that goes
//! through every fixture, the six post-processors among them, writes
//! them too.

use super::*;

/// The ball's radius, mm, and where its axis is.
const BALL_MM: f64 = 10.0;
const BALL_AT: (f64, f64) = (25.0, 25.0);

/// The block from (15, 17), 20 × 16 mm and 12 mm high.
const BLOCK: (f64, f64, f64, f64) = (15.0, 17.0, 35.0, 33.0);
const BLOCK_TOP_MM: f64 = 12.0;

/// `project` with every surface operation to the model's edge.
fn to_edge(mut project: Project) -> Project {
    for op in &mut project.operations {
        match op {
            Operation::SurfaceRough(rough) => rough.boundary = Boundary::ToModelEdge,
            Operation::SurfaceFinish(finish) => finish.boundary = Boundary::ToModelEdge,
            _ => {}
        }
    }
    project
}

/// A ball of radius 10 mm at (25, 25) on the bottom of a 50 × 50 ×
/// 20 mm stock: instance `b`, with a rough leaving 0.3 mm and a
/// Parallel finish, both to the model's edge.
pub(super) fn ball() -> Project {
    let mut project = bare(50.0, 50.0, 20.0);
    project
        .models
        .push(mesh_model("m1", shapes::ball(BALL_MM, 48, 12).mesh()));
    let outline = Polyline::new(
        (0..48)
            .map(|k| {
                let a = f64::from(k) * std::f64::consts::TAU / 48.0;
                dc_geometry::Vertex::line(BALL_MM * a.cos(), BALL_MM * a.sin())
            })
            .collect(),
        true,
    );
    place(
        &mut project,
        "b",
        Some("m1"),
        outline,
        BALL_AT,
        Some((0.0, 20.0)),
    );
    project
        .operations
        .push(Operation::SurfaceRough(rough(&["b"], 0.3)));
    project
        .operations
        .push(Operation::SurfaceFinish(finish(&["b"])));
    to_edge(project)
}

/// A block 20 × 16 × 12 mm from (15, 17) on the bottom of the same
/// stock: instance `k`, with the same two operations.
pub(super) fn block() -> Project {
    let mut project = bare(50.0, 50.0, 20.0);
    let mesh = shapes::block(
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(20.0, 16.0, BLOCK_TOP_MM),
    );
    project.models.push(mesh_model("m1", &mesh));
    place(
        &mut project,
        "k",
        Some("m1"),
        rect(20.0, 16.0),
        (BLOCK.0, BLOCK.1),
        Some((0.0, BLOCK_TOP_MM)),
    );
    project
        .operations
        .push(Operation::SurfaceRough(rough(&["k"], 0.3)));
    project
        .operations
        .push(Operation::SurfaceFinish(finish(&["k"])));
    to_edge(project)
}

/// `project` with its finish cut by the end mill after a cleanup of
/// the walls and floors its rough left.
pub(super) fn cleaned(mut project: Project) -> Project {
    for op in &mut project.operations {
        if let Operation::SurfaceFinish(finish) = op {
            finish.tool = dc_project::ToolId::new("t1");
            finish.cleanup = Some(dc_project::Cleanup {
                walls: true,
                floors: true,
            });
        }
    }
    project
}

/// How far `p` is outside the ball's outline, mm.
fn beyond_ball(p: Point3) -> f64 {
    (p.x - BALL_AT.0).hypot(p.y - BALL_AT.1) - BALL_MM
}

/// How far `p` is outside the fixture's model, and its rim there.
fn outside(fixture: &str, p: Point3) -> (f64, f64) {
    if fixture.starts_with("ball") {
        (beyond_ball(p), BALL_MM)
    } else {
        (to_rect(p, BLOCK).0, BLOCK_TOP_MM)
    }
}

/// The fixtures of this module in the parent's list, and their
/// operations.
const WRITTEN: [(&str, &[&str]); 5] = [
    ("ball to edge", &["rough", "finish"]),
    ("block to edge", &["rough", "finish"]),
    ("ball to edge waterline", &["finish"]),
    ("ball to edge constant scallop", &["finish"]),
    ("ball to edge cleanup", &["finish"]),
];

/// No block of a written program ends below the rim outside the
/// outline: the equator's height round the ball, the top round the
/// block, for the rough, the three strategies and the cleanup, in
/// millimetres and in inches. So none is within 9.9 mm of the stock's
/// bottom there, where the old boundary cut to it.
#[test]
fn a_program_to_the_models_edge_stays_above_the_rim() {
    for (fixture, ops) in WRITTEN {
        for op in ops {
            for units in [Units::Mm, Units::Inch] {
                let written = Written::of(fixture, op, "grblhal", units);
                let tolerance_mm = height_tolerance_mm(units);
                let mut beside = 0;
                for (line, from, to) in written.cuts() {
                    for end in [from, to] {
                        let (beyond_mm, rim_mm) = outside(fixture, end);
                        if beyond_mm <= 0.01 {
                            continue;
                        }
                        beside += 1;
                        assert!(
                            end.z >= rim_mm - tolerance_mm && end.z >= 9.9,
                            "{fixture} {op} in {units:?}, line {line}: {} under the rim {rim_mm} at ({}, {})",
                            end.z,
                            end.x,
                            end.y
                        );
                    }
                }
                assert!(beside > 10, "{fixture} {op}: {beside} ends outside");
            }
        }
    }
}

/// Sabotage: a block of a good program lowered below the rim outside
/// the outline is refused, with the operation and the line. A finish's
/// point beside the ball lowered 0.05 mm under the equator's height is
/// inside the model or below the floor; a rough's cut round the ball
/// or the block lowered half a millimetre under the rim is in no level
/// of its own.
#[test]
fn a_program_lowered_below_the_rim_is_refused() {
    for units in [Units::Mm, Units::Inch] {
        for fixture in [
            "ball to edge",
            "ball to edge waterline",
            "ball to edge constant scallop",
            "ball to edge cleanup",
        ] {
            let written = Written::of(fixture, "finish", "grblhal", units);
            written
                .held(&written.text)
                .unwrap_or_else(|e| panic!("{fixture}: the good program: {e}"));
            let (line, _, to) = written.pick(|_, to| {
                let d = beyond_ball(to);
                (d > 0.3 && d < 1.4 && to.z < BALL_MM + 0.2).then_some(to.z)
            });
            let low = Point3::new(to.x, to.y, BALL_MM - 0.05);
            let result = written.held(&written.with_end(line, low));
            assert!(
                matches!(
                    &result,
                    Err(ExportError::InsideModel { op, line: at, .. }
                        | ExportError::BelowSurfaceFloor { op, line: at, .. })
                        if op.as_str() == "finish" && *at == line
                ),
                "{fixture} in {units:?}, line {line}: {result:?}"
            );
        }
        for fixture in ["ball to edge", "block to edge"] {
            let written = Written::of(fixture, "rough", "grblhal", units);
            written
                .held(&written.text)
                .unwrap_or_else(|e| panic!("{fixture}: the good rough: {e}"));
            // The lowest level cut that stays outside the outline.
            let (line, _, to) = written.pick(|from, to| {
                let level = (from.z - to.z).abs() < 1e-6;
                (level && outside(fixture, from).0 > 0.5 && outside(fixture, to).0 > 0.5)
                    .then_some(to.z)
            });
            let rim_mm = outside(fixture, to).1;
            let low = Point3::new(to.x, to.y, rim_mm - 0.5);
            let result = written.held(&written.with_end(line, low));
            assert!(
                matches!(
                    &result,
                    Err(ExportError::InsideModel { op, line: at, .. }
                        | ExportError::InKeptMaterial { op, line: at, .. }
                        | ExportError::BelowSurfaceFloor { op, line: at, .. })
                        if op.as_str() == "rough" && *at == line
                ),
                "{fixture} in {units:?}, line {line}: {result:?}"
            );
        }
    }
}
