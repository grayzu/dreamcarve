// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A Waterline Surface Finish's editor, as the book's writer found it
//! (phase 7 worklog, slice 16): switching a *Both ways* Parallel to
//! Waterline, and the Step-down field while a scallop height sets the
//! step-down. On the cone's Waterline golden project, whose finish `o1`
//! cuts with a 6 mm ball nose of step-down 0.6 mm.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::editor::{self, fields};
use dc_app::{Command, Strings};
use dc_project::{FinishDirection, FinishStrategy, Operation, Project, SurfaceFinishOp};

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

/// Capability 144: a Waterline's Direction is Conventional or Climb.
/// Switching a Parallel set to *Both ways* to Waterline leaves a valid
/// direction, Conventional, the documented default, in the same command
/// and undo step: before, it left Direction with nothing chosen and the
/// generator refused the operation (`SurfaceRingDirection`). A Climb
/// Parallel stays Climb. A Constant scallop is cut one way too
/// (`SurfaceScallopDirection`, slice 17) and is switched to the same
/// way.
#[test]
fn switching_both_ways_to_waterline_leaves_conventional() {
    let mut project = cone();
    for (strategy_to, (from, to)) in [FinishStrategy::Waterline, FinishStrategy::ConstantScallop]
        .into_iter()
        .flat_map(|s| {
            [
                (FinishDirection::BothWays, FinishDirection::Conventional),
                (FinishDirection::Climb, FinishDirection::Climb),
                (FinishDirection::Conventional, FinishDirection::Conventional),
            ]
            .map(|pair| (s, pair))
        })
    {
        let parallel = Operation::SurfaceFinish(SurfaceFinishOp {
            strategy: FinishStrategy::Parallel,
            direction: from,
            ..finish(&project)
        });
        project.operations = vec![parallel.clone()];
        let strategy = row(&parallel, "strategy");
        let index = editor::surface::STRATEGIES
            .iter()
            .position(|s| *s == strategy_to)
            .unwrap();
        let Some(Command::UpdateOperation(Operation::SurfaceFinish(next))) =
            editor::choose(&project, &parallel, strategy, index).unwrap()
        else {
            panic!("one UpdateOperation");
        };
        assert_eq!(next.strategy, strategy_to);
        assert_eq!(next.direction, to, "{strategy_to:?} from {from:?}");
        // The Direction row has a choice, and one it offers.
        let next = Operation::SurfaceFinish(next);
        let direction = row(&next, "direction");
        let chosen = editor::choice(&next, direction).expect("a direction chosen");
        assert!(
            editor::surface::offered(direction, &next).contains(&chosen),
            "{strategy_to:?} from {from:?}"
        );
    }
}

/// While a ball nose's scallop height sets a Waterline's step-down, the
/// Step-down field shows the step-down that will be used, not the
/// tool's: `spacing · sin(Slope from)`, here 2·√(2·3·0.02 − 0.02²) ·
/// sin 45° = 0.4891 mm, as its placeholder, and says why
/// (`step_down_set_by_scallop`, the field's help while it is so).
/// Cleared, or with a Parallel, the field is the tool's again.
#[test]
fn the_step_down_field_shows_what_the_scallop_height_sets() {
    let strings = Strings::english();
    let mut project = cone();
    let op = Operation::SurfaceFinish(SurfaceFinishOp {
        scallop_height_mm: Some(0.02),
        slope_min_deg: Some(45.0),
        slope_max_deg: Some(90.0),
        step_down_mm: None,
        ..finish(&project)
    });
    project.operations = vec![op.clone()];
    let step_down = row(&op, "step_down_mm");
    let shown = editor::placeholder(&project, &strings, &op, step_down).unwrap();
    assert_eq!(shown, "scallop's: 0.4891 mm");
    let why = editor::surface::step_down_set_by_scallop(&project, &strings, &op)
        .expect("the scallop height sets it");
    assert!(
        why.contains("0.4891 mm") && why.contains("Scallop height"),
        "{why}"
    );
    // A value of its own is not used while the scallop height sets it:
    // the field says so, with the value that is.
    let own = Operation::SurfaceFinish(SurfaceFinishOp {
        step_down_mm: Some(1.0),
        ..finish_of(&op)
    });
    let why = editor::surface::step_down_set_by_scallop(&project, &strings, &own).unwrap();
    assert!(why.contains("0.4891 mm"), "{why}");

    // No scallop height, or a Parallel: the tool's, and nothing to say.
    for other in [
        SurfaceFinishOp {
            scallop_height_mm: None,
            ..finish_of(&op)
        },
        SurfaceFinishOp {
            strategy: FinishStrategy::Parallel,
            ..finish_of(&op)
        },
    ] {
        let other = Operation::SurfaceFinish(other);
        assert_eq!(
            editor::surface::step_down_set_by_scallop(&project, &strings, &other),
            None
        );
    }
    let cleared = Operation::SurfaceFinish(SurfaceFinishOp {
        scallop_height_mm: None,
        ..finish_of(&op)
    });
    assert_eq!(
        editor::placeholder(&project, &strings, &cleared, step_down).as_deref(),
        Some("tool's: 0.6 mm")
    );
}

fn finish_of(op: &Operation) -> SurfaceFinishOp {
    match op {
        Operation::SurfaceFinish(finish) => finish.clone(),
        other => panic!("a Surface Finish: {other:?}"),
    }
}

/// The Direction field's help says what each strategy offers: a
/// Parallel's Conventional, Climb and *Both ways*; a Waterline's and a
/// Constant scallop's Conventional and Climb alone, with why (each ring
/// or pass is one curve cut one way) and which way round Climb goes.
/// Before, one help served all three and spoke of a Waterline only.
#[test]
fn the_direction_help_is_each_strategys_own() {
    let strings = Strings::english();
    let project = cone();
    let help = |strategy: FinishStrategy| {
        let op = Operation::SurfaceFinish(SurfaceFinishOp {
            strategy,
            ..finish(&project)
        });
        strings
            .get(editor::surface::help_of(&op, row(&op, "direction")))
            .to_owned()
    };
    let parallel = help(FinishStrategy::Parallel);
    assert!(
        parallel.contains("Both ways") && !parallel.contains("Waterline"),
        "{parallel}"
    );
    let waterline = help(FinishStrategy::Waterline);
    let scallop = help(FinishStrategy::ConstantScallop);
    for (name, said) in [("Waterline", &waterline), ("Constant scallop", &scallop)] {
        assert!(said.contains(name), "{said}");
        assert!(
            said.contains("Conventional") && said.contains("Climb"),
            "{said}"
        );
        assert!(said.contains("Both ways is not offered"), "{said}");
        assert!(!said.contains("halves the travel"), "{said}");
    }
    assert!(waterline.contains("clockwise round a boss"), "{waterline}");
    assert!(
        scallop.contains("counterclockwise round a dome"),
        "{scallop}"
    );
}
