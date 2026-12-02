// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A Surface Finish's cleanup after roughing in the editor
//! (capability 146): a ball nose cleans walls only, so the panel does
//! not offer it Floors, and *After roughing* switched on with it asks
//! for the walls alone. Before, it asked for both and the generator
//! refused the finish at once (`surface_cleanup_cutter`) with nothing in
//! the panel saying why (the review's `h9`). On the cone's Waterline
//! golden project, whose finish `o1` cuts with a 6 mm ball nose.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::Command;
use dc_app::editor::{self, fields};
use dc_project::{Cleanup, Operation, Project, SurfaceFinishOp, ToolKind};

/// The cone's Waterline golden project.
fn cone() -> Project {
    common::load_dcv(
        &common::repo_root().join("tests/golden/surface-cone-waterline/dreamcarve.dcv"),
    )
}

/// The project's finish, `o1`.
fn finish(project: &Project) -> SurfaceFinishOp {
    match project.operations.first() {
        Some(Operation::SurfaceFinish(finish)) => finish.clone(),
        other => panic!("a Surface Finish: {other:?}"),
    }
}

fn row(op: &Operation, key: &str) -> &'static fields::Row {
    fields::rows(op)
        .into_iter()
        .find(|row| row.key == key)
        .unwrap_or_else(|| panic!("a `{key}` row"))
}

/// The keys of the rows the editor draws for `op`.
fn shown(project: &Project, op: &Operation) -> Vec<&'static str> {
    editor::groups_shown(project, op)
        .into_iter()
        .flat_map(|(_, rows)| rows)
        .map(|row| row.key)
        .collect()
}

/// Switched on with the ball nose, *After roughing* asks for the walls
/// alone, in one command, and the panel has a Walls row and no Floors
/// row. With an end mill it asks for both and shows both.
#[test]
fn a_ball_nose_is_offered_the_walls_alone() {
    let mut project = cone();
    let ball = finish(&project);
    assert!(
        project
            .tools
            .iter()
            .any(|t| t.id == ball.tool && t.cutter == ToolKind::BallNose)
    );
    let op = Operation::SurfaceFinish(ball.clone());
    project.operations = vec![op.clone()];
    let Some(Command::UpdateOperation(Operation::SurfaceFinish(on))) =
        editor::switch(&project, &op, row(&op, "cleanup"), true).unwrap()
    else {
        panic!("one update");
    };
    assert_eq!(
        on.cleanup,
        Some(Cleanup {
            walls: true,
            floors: false
        })
    );
    let on = Operation::SurfaceFinish(on);
    let keys = shown(&project, &on);
    assert!(keys.contains(&"cleanup") && keys.contains(&"cleanup.walls"));
    assert!(!keys.contains(&"cleanup.floors"), "{keys:?}");

    // An end mill cleans both.
    let mut end_mill = dc_project::test_support::tool_6_35_upcut();
    end_mill.id = dc_project::ToolId::new("em");
    project.tools.push(end_mill.clone());
    let milled = Operation::SurfaceFinish(SurfaceFinishOp {
        tool: end_mill.id,
        ..ball
    });
    let Some(Command::UpdateOperation(Operation::SurfaceFinish(on))) =
        editor::switch(&project, &milled, row(&milled, "cleanup"), true).unwrap()
    else {
        panic!("one update");
    };
    assert_eq!(
        on.cleanup,
        Some(Cleanup {
            walls: true,
            floors: true
        })
    );
    let keys = shown(&project, &Operation::SurfaceFinish(on));
    assert!(keys.contains(&"cleanup.walls") && keys.contains(&"cleanup.floors"));
}

/// A file that still asks a ball nose for the floors shows Floors, so it
/// can be cleared: the panel never hides a value that is set.
#[test]
fn floors_a_file_asks_of_a_ball_nose_show() {
    let project = cone();
    let op = Operation::SurfaceFinish(SurfaceFinishOp {
        cleanup: Some(Cleanup {
            walls: true,
            floors: true,
        }),
        ..finish(&project)
    });
    assert!(shown(&project, &op).contains(&"cleanup.floors"));
}

/// Choosing a ball nose for a finish whose cleanup asks for the floors
/// turns the floors off in the same command, one undo step; a cleanup
/// left with neither pass (a V-bit, which cleans nothing) is switched
/// off, and *After roughing* is then not offered it. An end mill keeps
/// what was asked.
#[test]
fn choosing_a_ball_nose_turns_the_floors_off() {
    let mut project = cone();
    let original = finish(&project);
    let ball = original.tool.clone();
    let mut end_mill = dc_project::test_support::tool_6_35_upcut();
    end_mill.id = dc_project::ToolId::new("em");
    let mut v_bit = dc_project::test_support::tool_v_bit_90();
    v_bit.id = dc_project::ToolId::new("v");
    project.tools.extend([end_mill.clone(), v_bit.clone()]);
    let both = Cleanup {
        walls: true,
        floors: true,
    };
    let milled = Operation::SurfaceFinish(SurfaceFinishOp {
        tool: end_mill.id.clone(),
        cleanup: Some(both),
        ..original.clone()
    });
    project.operations = vec![milled.clone()];
    let chosen = |tool: &dc_project::ToolId| match editor::set_tool(
        &project,
        &milled,
        row(&milled, "tool"),
        tool,
    )
    .unwrap()
    {
        Some(Command::UpdateOperation(Operation::SurfaceFinish(next))) => next,
        other => panic!("one update: {other:?}"),
    };
    let next = chosen(&ball);
    assert_eq!(next.tool, ball);
    assert_eq!(
        next.cleanup,
        Some(Cleanup {
            walls: true,
            floors: false
        })
    );
    let next = chosen(&v_bit.id);
    assert_eq!(next.cleanup, None);
    assert!(!shown(&project, &Operation::SurfaceFinish(next)).contains(&"cleanup"));

    // From the ball nose back to the end mill: the walls stay as asked.
    let walls = Operation::SurfaceFinish(SurfaceFinishOp {
        cleanup: Some(Cleanup {
            walls: true,
            floors: false,
        }),
        ..original
    });
    let Some(Command::UpdateOperation(Operation::SurfaceFinish(next))) =
        editor::set_tool(&project, &walls, row(&walls, "tool"), &end_mill.id).unwrap()
    else {
        panic!("one update");
    };
    assert_eq!(
        next.cleanup,
        Some(Cleanup {
            walls: true,
            floors: false
        })
    );
}
