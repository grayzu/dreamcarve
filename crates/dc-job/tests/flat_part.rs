// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A flat part as thick as its stock, through the whole pipeline (the
//! maintainer's flat ratchet part, 2026-12-06): a generated bar with shallow
//! teeth, 66 × 12 × 6 mm in 6 mm stock, with the default surface
//! operations, to the model's edge. Its valleys are narrower than the
//! roughing end mill at every level, so the rough has nothing to cut,
//! which must not stop the export; and the finish, which meets the
//! stock no rough took, is told how deep it really cuts: the valleys,
//! 3 mm, and not the stock's whole thickness.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::sync::Arc;

use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Polyline, Transform};
use dc_job::{EstimateConfig, ProgramSplit};
use dc_project::test_support::{
    relief_project, sample_project, sample_surface_finish, sample_surface_rough,
};
use dc_project::{
    Boundary, DefinitionId, FeatureDefinition, FeatureInstance, InstanceId, MeshData, MeshModel,
    MeshUnits, Model, ModelId, ModelShape, Operation, OperationId, PostProcessorRef, Project,
    SurfaceFinishOp, SurfaceRoughOp, ToolId, UpAxis,
};

use common::DATE;

/// Where the bar's corner is on the stock.
const BAR_AT: (f64, f64) = (17.0, 24.0);

/// The toothed bar (`dc_geometry::mesh::shapes::toothed_bar`) on the
/// bottom of 100 × 60 × 6 mm stock, with the relief's tools: a Surface
/// Rough `o2` with the 6.35 mm end mill and a Surface Finish `o3` with
/// the 3.175 mm ball nose, both to the model's edge.
fn toothed_project() -> Project {
    let mut project = relief_project();
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    project.tabs.clear();
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 60.0;
    project.stock.thickness_mm = Some(6.0);
    let bar = shapes::toothed_bar(5, 12.0, 12.0, 3.0, 3.0, 6.0);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a file holds single precision"
    )]
    let positions: Vec<[f32; 3]> = bar
        .mesh()
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    project.models = vec![Model {
        id: ModelId::new("m1"),
        name: "bar".into(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(&positions, bar.mesh().triangles())),
        }),
        seen_from: dc_project::Face::Top,
    }];
    let definition = FeatureDefinition {
        id: DefinitionId::new("d-bar"),
        name: "bar".into(),
        shape: None,
        profiles: vec![Polyline::rect(Point::new(0.0, 0.0), 66.0, 12.0)],
        model: Some(ModelId::new("m1")),
    };
    project.instances.push(FeatureInstance {
        id: InstanceId::new("bar"),
        definition: definition.id.clone(),
        transform: Transform::translate(BAR_AT.0, BAR_AT.1),
        name: "bar".into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: Some(6.0),
        z_bottom_mm: Some(0.0),
    });
    project
        .definitions
        .insert(definition.id.clone(), definition);
    project.operations = vec![
        Operation::SurfaceRough(SurfaceRoughOp {
            targets: vec![InstanceId::new("bar")],
            step_down_mm: Some(2.0),
            leave_radial_mm: 0.3,
            leave_axial_mm: 0.3,
            boundary: Boundary::ToModelEdge,
            ..sample_surface_rough()
        }),
        Operation::SurfaceFinish(SurfaceFinishOp {
            targets: vec![InstanceId::new("bar")],
            boundary: Boundary::ToModelEdge,
            ..sample_surface_finish()
        }),
    ];
    project
}

/// The fixture is a project a user could have.
#[test]
fn the_toothed_bar_is_a_valid_project() {
    let project = toothed_project();
    let errors: Vec<_> = dc_project::validate(&project)
        .into_iter()
        .filter(dc_project::Problem::is_error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

/// A Surface Rough with nothing to cut is a warning on the rough, as a
/// Pocket with no room is, and not an error: the finish is still
/// exported, on every bundled post-processor, and the rough writes no
/// motion.
#[test]
fn a_rough_with_nothing_to_cut_does_not_stop_the_export() {
    for post in ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"] {
        let mut project = toothed_project();
        project.post_processor = PostProcessorRef::latest(post).expect("a bundled post");
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(
            built.findings.errors.is_empty(),
            "{post}: {:?}",
            built.findings.errors
        );
        let said: Vec<_> = built
            .findings
            .warnings
            .iter()
            .filter(|w| w.code.as_deref() == Some("surface_no_room"))
            .collect();
        assert_eq!(said.len(), 1, "{post}: {:?}", built.findings.warnings);
        assert_eq!(said[0].op, Some(OperationId::new("o2")), "{post}");
        assert!(!built.programs.is_empty(), "{post}: the finish is exported");
        let lines = built.programs.iter().flat_map(|p| p.text.lines()).count();
        assert!(lines > 50, "{post}: {lines} lines of program");
        let runs = built.generated.expect("every operation generates");
        let rough = runs
            .iter()
            .filter(|run| run.op.id() == &OperationId::new("o2"))
            .map(|run| run.toolpath.moves.len())
            .sum::<usize>();
        assert_eq!(rough, 0, "{post}: the rough moves nowhere");
    }
}

/// `surface_finish_outside_rough` says how deep the stock the finish
/// meets is, from the surface the finish is cut on: the deepest its
/// tool goes there. On the bar that is in the valleys, where the ball
/// rests against a tooth's wall and the next one's slope, 2.55 mm
/// under the stock top by the ball's geometry, and not the 6 mm from
/// the stock top to the model's bottom, which nothing here is cut to.
#[test]
fn a_finish_is_told_how_deep_it_really_cuts() {
    let mut project = toothed_project();
    project
        .operations
        .retain(|op| matches!(op, Operation::SurfaceFinish(_)));
    let [found] = &dc_job::finish_outside_rough(&project)[..] else {
        panic!("{:?}", dc_job::finish_outside_rough(&project));
    };
    // The ball of radius r against an upright wall and a 1 in 4 slope:
    // its tip is r (√17 − 3) / 4 above the valley's foot.
    let radius_mm = 3.175 / 2.0;
    let resting_mm = 3.0 - radius_mm * (17.0_f64.sqrt() - 3.0) / 4.0;
    assert!(
        found.depth_mm <= resting_mm + 1e-6 && found.depth_mm > resting_mm - 0.1,
        "{} mm, where the ball rests {resting_mm} mm down",
        found.depth_mm
    );
    // And it is what the finish cuts: its own deepest move.
    let Operation::SurfaceFinish(finish) = &project.operations[0] else {
        unreachable!()
    };
    let (toolpath, _) = dc_cam::generate_surface_finish(&project, finish).unwrap();
    let lowest = toolpath
        .moves
        .iter()
        .filter(|mv| mv.feed_mm_min.is_some())
        .map(|mv| mv.to.z)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (found.depth_mm - (6.0 - lowest)).abs() < 0.05,
        "told {} mm, cuts {} mm",
        found.depth_mm,
        6.0 - lowest
    );
    let text = found.to_string();
    assert!(text.contains("up to 2.5"), "{text}");
}

/// [`toothed_project`] with the sample's Profile `o1` round the bar
/// after the finish, cut with the rough's own end mill: three tool runs
/// as the operations are listed, the first of which cuts nothing.
fn toothed_and_profiled() -> Project {
    let mut project = toothed_project();
    let Some(Operation::Profile(mut profile)) = sample_project().operations.into_iter().next()
    else {
        panic!("the sample has a Profile");
    };
    profile.targets = vec![InstanceId::new("bar")];
    project.operations.push(Operation::Profile(profile));
    project
}

/// Each bundled post-processor with each way its programs are split.
fn posts_and_splits() -> Vec<(&'static str, ProgramSplit)> {
    let mut all = Vec::new();
    for post in ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"] {
        all.push((post, ProgramSplit::ProgramPerTool));
        let has_m6 = PostProcessorRef::latest(post)
            .expect("a bundled post")
            .resolve()
            .expect("a bundled post")
            .tool_change
            .has_m6();
        if has_m6 {
            all.push((post, ProgramSplit::OneProgram));
        }
    }
    all
}

/// An operation that cuts nothing is left out of what is written
/// (decided 2026-12-06): no program of its own, and in one program for
/// all tools no tool change, on every post-processor and both splits.
/// The programs are those of the project without the rough, byte for
/// byte; its warning stays; the summary says it was left out; and the
/// estimates and the simulation's plan are of the runs written (S22).
#[test]
fn a_rough_that_cuts_nothing_writes_no_program() {
    let estimate = EstimateConfig::default();
    for (post, split) in posts_and_splits() {
        let mut project = toothed_and_profiled();
        project.post_processor = PostProcessorRef::latest(post).expect("a bundled post");
        let mut without = project.clone();
        without
            .operations
            .retain(|op| !matches!(op, Operation::SurfaceRough(_)));
        let built = dc_job::build(&project, split, DATE);
        let plain = dc_job::build(&without, split, DATE);
        let said = format!("{post}, {split:?}");
        assert!(
            built.findings.errors.is_empty(),
            "{said}: {:?}",
            built.findings.errors
        );
        assert!(
            plain.findings.errors.is_empty(),
            "{said}: {:?}",
            plain.findings.errors
        );

        // What is written is what the project without the rough writes.
        let texts = |built: &dc_job::Built| -> Vec<String> {
            built.programs.iter().map(|p| p.text.clone()).collect()
        };
        assert_eq!(built.programs.len(), plain.programs.len(), "{said}");
        assert_eq!(texts(&built), texts(&plain), "{said}");
        assert_eq!(
            dc_job::program_names(&project, "bar", &built.programs),
            dc_job::program_names(&without, "bar", &plain.programs),
            "{said}"
        );
        match split {
            ProgramSplit::OneProgram => {
                assert_eq!(built.programs.len(), 1, "{said}");
                let changes = built.programs[0]
                    .text
                    .lines()
                    .filter(|line| line.split_whitespace().any(|word| word == "M6"))
                    .count();
                assert_eq!(
                    changes, 1,
                    "{said}: the finish, then one change to the Profile's tool"
                );
                assert_eq!(built.programs[0].first_tool.id, ToolId::new("t2"), "{said}");
            }
            _ => {
                let tools: Vec<&str> = built
                    .programs
                    .iter()
                    .map(|p| p.first_tool.id.as_str())
                    .collect();
                assert_eq!(tools, ["t2", "t1"], "{said}: the finish, then the Profile");
            }
        }

        // Its warning stays, on the rough.
        let no_room = built
            .findings
            .warnings
            .iter()
            .filter(|w| w.code.as_deref() == Some("surface_no_room"))
            .count();
        assert_eq!(no_room, 1, "{said}: {:?}", built.findings.warnings);

        // The summary says so, in a line, and the other lines are as
        // they are without it.
        let runs = built.generated.clone().expect("every operation generates");
        let plain_runs = plain.generated.clone().expect("every operation generates");
        let lines = dc_job::describe_operations(&project, &runs);
        assert_eq!(
            lines.first().map(String::as_str),
            Some("o2 `Rough` cuts nothing and is left out"),
            "{said}"
        );
        assert_eq!(
            lines[1..],
            dc_job::describe_operations(&without, &plain_runs)[..],
            "{said}"
        );
        assert_eq!(
            dc_job::summary::left_out(&project, &runs),
            ["o2 `Rough` cuts nothing and is left out"],
            "{said}"
        );
        assert!(dc_job::summary::left_out(&without, &plain_runs).is_empty());

        // The estimates are of the programs written.
        let (rows, total) =
            dc_job::summarize(&project, &runs, built.programs.clone(), split, &estimate);
        let (plain_rows, plain_total) = dc_job::summarize(
            &without,
            &plain_runs,
            plain.programs.clone(),
            split,
            &estimate,
        );
        assert_eq!(total, plain_total, "{said}");
        assert_eq!(rows.len(), plain_rows.len(), "{said}");
        for (row, plain_row) in rows.iter().zip(&plain_rows) {
            assert!(!row.operations.contains(&OperationId::new("o2")), "{said}");
            assert_eq!(row.operations, plain_row.operations, "{said}");
            assert_eq!(row.runs, plain_row.runs, "{said}");
            assert_eq!(row.estimate, plain_row.estimate, "{said}");
            assert_eq!(row.before, plain_row.before, "{said}");
            assert!(row.estimate.is_some(), "{said}");
        }

        // The simulation reads the runs export writes (S22).
        let plan = dc_job::simulate::plan(&project, &runs, &estimate).expect("a plan");
        let plain_plan = dc_job::simulate::plan(&without, &plain_runs, &estimate).expect("a plan");
        let planned = |plan: &dc_job::simulate::Plan| -> Vec<(String, String, u64)> {
            plan.boards
                .iter()
                .flat_map(|b| &b.runs)
                .map(|r| (r.op.to_string(), r.tool.to_string(), r.key))
                .collect()
        };
        assert_eq!(planned(&plan), planned(&plain_plan), "{said}");
        assert_eq!(planned(&plan).len(), 2, "{said}");
    }
}

/// A project none of whose operations cuts anything has no program to
/// write, and export says so and stops.
#[test]
fn nothing_cut_at_all_is_an_error() {
    let mut project = toothed_project();
    project
        .operations
        .retain(|op| matches!(op, Operation::SurfaceRough(_)));
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    assert!(built.programs.is_empty());
    let [error] = &built.findings.errors[..] else {
        panic!("{:?}", built.findings.errors);
    };
    assert!(error.message.contains("cuts anything"), "{}", error.message);
}

/// A rough clears only what it cuts (decided 2026-12-06): the bar's
/// rough, whose end mill fits at none of its levels, clears nothing, so
/// the finish after it is told it meets uncut stock, and how deep, as
/// it is told with no rough at all. With an end mill that fits the
/// valleys the rough clears them and the finish is told nothing.
#[test]
fn a_rough_that_cuts_nothing_clears_nothing() {
    let project = toothed_project();
    let [found] = &dc_job::finish_outside_rough(&project)[..] else {
        panic!("{:?}", dc_job::finish_outside_rough(&project));
    };
    assert_eq!(found.finish, OperationId::new("o3"));
    assert_eq!(found.roughs, [OperationId::new("o2")]);
    assert_eq!(found.past_mm, None, "nothing at all is cleared");
    let mut alone = project.clone();
    alone
        .operations
        .retain(|op| matches!(op, Operation::SurfaceFinish(_)));
    let [by_itself] = &dc_job::finish_outside_rough(&alone)[..] else {
        panic!("{:?}", dc_job::finish_outside_rough(&alone));
    };
    assert!((found.depth_mm - by_itself.depth_mm).abs() < 1e-9);
    assert!(
        found.depth_mm > 2.4 && found.depth_mm < 2.6,
        "{}",
        found.depth_mm
    );
    let text = found.to_string();
    assert!(
        text.contains("operation `o2` before it cuts nothing where it cuts")
            && text.contains("uncut stock up to 2.5"),
        "{text}"
    );
    // And `build` raises it, on the finish, beside the rough's own.
    let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    let codes: Vec<(&str, Option<&str>)> = built
        .findings
        .warnings
        .iter()
        .filter_map(|w| Some((w.code.as_deref()?, w.op.as_ref().map(OperationId::as_str))))
        .filter(|(code, _)| code.starts_with("surface_"))
        .collect();
    assert!(
        codes.contains(&("surface_no_room", Some("o2"))),
        "{codes:?}"
    );
    assert!(
        codes.contains(&("surface_finish_outside_rough", Some("o3"))),
        "{codes:?}"
    );

    // An end mill of 3.175 mm in 1 mm steps, leaving nothing, fits the
    // valleys at the levels they are wide enough at.
    let mut fits = project.clone();
    let mut small = fits.tools[0].clone();
    small.id = ToolId::new("t-small");
    small.name = "1/8 end mill".into();
    small.diameter_mm = 3.175;
    fits.tools.push(small);
    let Operation::SurfaceRough(rough) = &mut fits.operations[0] else {
        unreachable!()
    };
    rough.tool = ToolId::new("t-small");
    rough.step_down_mm = Some(1.0);
    rough.leave_radial_mm = 0.0;
    rough.leave_axial_mm = 0.0;
    let rough = rough.clone();
    let (toolpath, warnings) = dc_cam::generate_surface_rough(&fits, &rough).unwrap();
    assert!(
        warnings
            .iter()
            .all(|w| w.code().as_str() != "surface_no_room")
    );
    assert!(toolpath.moves.iter().any(|mv| mv.feed_mm_min.is_some()));
    assert_eq!(dc_job::finish_outside_rough(&fits), []);
}
