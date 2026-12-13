// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Stop after in validation (stop-after spec, capability 242,
//! acceptance 267): a note too long or on two lines is an error at the
//! note; a stop on a disabled operation, or with nothing enabled after
//! it on its side, is a warning at the stop. Nothing else is said.

use super::super::*;
use crate::model::{Stock, StopAfter};
use crate::side::{Face, Flip, Sides};
use crate::test_support::{sample_engrave, sample_project};

/// The codes `p` raises about stops, each with its field.
fn stops(p: &Project) -> Vec<(&'static str, Option<String>)> {
    validate(p)
        .iter()
        .filter(|problem| problem.code().starts_with("stop_"))
        .map(|problem| (problem.code(), problem.field()))
        .collect()
}

fn stop(note: &str) -> Option<StopAfter> {
    Some(StopAfter {
        note: note.to_owned(),
    })
}

/// The sample's Profile `o1` with an Engrave `o4` after it.
fn two_ops() -> Project {
    let mut p = sample_project();
    p.operations.push(Operation::Engrave(sample_engrave()));
    p
}

#[test]
fn a_stop_between_two_operations_is_fine() {
    let mut p = two_ops();
    p.operations[0] = p.operations[0].clone().with_stop_after(stop(""));
    assert_eq!(stops(&p), []);
    p.operations[0] = p.operations[0]
        .clone()
        .with_stop_after(stop(&"x".repeat(64)));
    assert_eq!(stops(&p), []);
}

#[test]
fn a_note_too_long_or_on_two_lines_is_an_error() {
    let mut p = two_ops();
    for note in ["x".repeat(65), "Pin it\nthen go".to_owned()] {
        p.operations[0] = p.operations[0].clone().with_stop_after(stop(&note));
        assert_eq!(
            stops(&p),
            [(
                "stop_note_invalid",
                Some("operations[o1].stop_after.note".to_owned())
            )],
            "{note:?}"
        );
        assert!(validate(&p).iter().any(Problem::is_error));
    }
    // Characters, not bytes: 64 accented letters are fine.
    p.operations[0] = p.operations[0]
        .clone()
        .with_stop_after(stop(&"é".repeat(64)));
    assert_eq!(stops(&p), []);
}

#[test]
fn a_stop_that_ends_nothing_is_a_warning() {
    let mut p = two_ops();
    // On the last.
    p.operations[1] = p.operations[1].clone().with_stop_after(stop("x"));
    assert_eq!(
        stops(&p),
        [(
            "stop_after_last",
            Some("operations[o4].stop_after".to_owned())
        )]
    );
    // On the first, with the one after it disabled.
    p.operations[1] = p.operations[1]
        .clone()
        .with_stop_after(None)
        .with_enabled(false);
    p.operations[0] = p.operations[0].clone().with_stop_after(stop("x"));
    assert_eq!(
        stops(&p),
        [(
            "stop_after_last",
            Some("operations[o1].stop_after".to_owned())
        )]
    );
    // On a disabled one.
    p.operations[1] = p.operations[1].clone().with_enabled(true);
    p.operations[0] = p.operations[0].clone().with_enabled(false);
    assert_eq!(
        stops(&p),
        [(
            "stop_after_disabled",
            Some("operations[o1].stop_after".to_owned())
        )]
    );
    for problem in validate(&p) {
        if problem.code().starts_with("stop_after") {
            assert_eq!(problem.severity(), Severity::Warning);
        }
    }
}

/// Stops are counted a side at a time: what follows on the other side
/// does not count.
#[test]
fn the_last_of_a_side_ends_nothing() {
    let mut p = two_ops();
    p.stock = Stock {
        thickness_mm: Some(18.0),
        sides: Sides::Two {
            flip: Flip::LeftToRight,
        },
        ..p.stock
    };
    if let Operation::Profile(profile) = &mut p.operations[0] {
        profile.tabs = None;
    }
    p.operations[1] = p.operations[1].clone().with_face(Face::Bottom);
    p.operations[0] = p.operations[0].clone().with_stop_after(stop("x"));
    assert_eq!(
        stops(&p),
        [(
            "stop_after_last",
            Some("operations[o1].stop_after".to_owned())
        )]
    );
}
