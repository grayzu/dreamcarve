// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Two-sided machining before it is built
//! (`docs/specs/phase-7/two-sided-design.md`, "Slices → 23"): until the
//! mirror (slice 25), the programs of a side (26) and the surfaces from
//! below (28) exist, no generator cuts a project with two sides or an
//! operation on the bottom side. Cutting one as if it had one side would
//! put the bottom's cuts into the top face.
//!
//! Each later slice replaces its half of this file with the tests of
//! what it builds.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    reason = "test code reports failure by panicking"
)]

use dc_cam::{
    CamError, generate_bore, generate_drill, generate_engrave, generate_inlay,
    generate_inlay_board, generate_photo, generate_pocket, generate_profile,
    generate_surface_finish, generate_surface_rough, generate_vcarve,
};
use dc_project::test_support::{
    photo_project, profile_mut, relief_project, sample_bore, sample_drill, sample_engrave,
    sample_inlay, sample_photo_v_carve, sample_pocket, sample_surface_finish, sample_surface_rough,
    sample_v_carve,
};
use dc_project::{Board, Face, Flip, Project, Sides};

/// What every generator says of `project` with its operation on `face`:
/// the kind, and the error, or `None` where it cut.
fn refusals(project: &Project, face: Face) -> Vec<(&'static str, Option<CamError>)> {
    let mut profile = profile_mut(&mut project.clone()).clone();
    profile.face = face;
    let (mut pocket, mut drill, mut bore, mut engrave) = (
        sample_pocket(),
        sample_drill(),
        sample_bore(),
        sample_engrave(),
    );
    let (mut carve, mut inlay, mut photo) =
        (sample_v_carve(), sample_inlay(), sample_photo_v_carve());
    let (mut rough, mut finish) = (sample_surface_rough(), sample_surface_finish());
    pocket.face = face;
    drill.face = face;
    bore.face = face;
    engrave.face = face;
    carve.face = face;
    inlay.face = face;
    photo.face = face;
    rough.face = face;
    finish.face = face;
    vec![
        ("profile", generate_profile(project, &profile).err()),
        ("pocket", generate_pocket(project, &pocket).err()),
        ("drill", generate_drill(project, &drill).err()),
        ("bore", generate_bore(project, &bore).err()),
        ("engrave", generate_engrave(project, &engrave).err()),
        ("v_carve", generate_vcarve(project, &carve).err()),
        ("inlay", generate_inlay(project, &inlay).err()),
        (
            "inlay, female",
            generate_inlay_board(project, &inlay, Board::Female).err(),
        ),
        (
            "inlay, male",
            generate_inlay_board(project, &inlay, Board::Male).err(),
        ),
        ("photo_v_carve", generate_photo(project, &photo).err()),
        (
            "surface_rough",
            generate_surface_rough(project, &rough).err(),
        ),
        (
            "surface_finish",
            generate_surface_finish(project, &finish).err(),
        ),
    ]
}

/// The slice that will cut `kind`: 28 for a surface operation, 26 for
/// every other.
fn slice_of(kind: &str) -> u8 {
    if kind.starts_with("surface") { 28 } else { 26 }
}

/// A project with a bitmap and two models, so that every kind has what
/// it cuts.
fn project() -> Project {
    let mut project = relief_project();
    project.bitmaps = photo_project().bitmaps;
    project
}

/// Every generator refuses a project cut from two sides, for either
/// flip and for an operation of either side, by a typed error that
/// names the operation, its side and the slice that builds it. The
/// refusal comes before anything else is asked, so nothing is cut.
#[test]
fn no_generator_cuts_a_two_sided_project_yet() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let mut two = project();
        two.stock.sides = Sides::Two { flip };
        for face in [Face::Top, Face::Bottom] {
            for (kind, refused) in refusals(&two, face) {
                let Some(CamError::SidesNotBuilt {
                    face: said, slice, ..
                }) = refused
                else {
                    panic!(
                        "{kind} on the {} side, {flip:?}: {refused:?}",
                        face.as_str()
                    );
                };
                assert_eq!(said, face, "{kind}");
                assert_eq!(slice, slice_of(kind), "{kind}");
            }
        }
    }
}

/// An operation on the bottom side is refused in a project with one
/// side too: validation calls that file an error
/// (`bottom_side_in_one_sided`), and a generator handed one all the same
/// does not cut it into the top face.
#[test]
fn no_generator_cuts_a_bottom_side_operation_yet() {
    let one = project();
    for (kind, refused) in refusals(&one, Face::Bottom) {
        assert!(
            matches!(
                refused,
                Some(CamError::SidesNotBuilt {
                    face: Face::Bottom,
                    ..
                })
            ),
            "{kind}: {refused:?}"
        );
    }
    let message = refusals(&one, Face::Bottom)[0]
        .1
        .clone()
        .unwrap()
        .to_string();
    assert_eq!(
        message,
        "operation `o1` is on the bottom side, and this build of DreamCarve cannot cut a two-sided project yet (two-sided machining, slice 26); nothing is exported"
    );
}

/// The refusal is of two sides alone: with one side and every operation
/// on the top, no generator says it.
#[test]
fn a_one_sided_project_is_not_refused() {
    for (kind, refused) in refusals(&project(), Face::Top) {
        assert!(
            !matches!(refused, Some(CamError::SidesNotBuilt { .. })),
            "{kind}: {refused:?}"
        );
    }
}
