// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the generators say of sides
//! (`docs/specs/phase-7/two-sided-design.md`, "Until a side can be cut"
//! and "Slices → 26, 28"). No generator knows of sides: each cuts the
//! view it is given, from above. One refusal stands for every kind. A
//! bottom-side operation handed over as the project draws it, not as its
//! side's view has it, is never cut into the top face. (What a surface
//! generator reads of two sides, the edge line, is held in
//! `surface::tests::sides`.)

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
use dc_project::{Board, Face, Flip, Operation, Project, Sides};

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

/// Whether `kind` is a surface operation.
fn is_surface(kind: &str) -> bool {
    kind.starts_with("surface")
}

/// A project with a bitmap and two models, so that every kind has what
/// it cuts.
fn project() -> Project {
    let mut project = relief_project();
    project.bitmaps = photo_project().bitmaps;
    project
}

/// A surface generator cuts a side's view of a two-sided project as
/// every other generator does (slice 28): for either flip and the view
/// of either face, with the relief's two surface operations on that
/// side, neither is refused, and each returns moves.
#[test]
fn a_surface_generator_cuts_a_side_view() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let mut two = project();
        two.stock.sides = Sides::Two { flip };
        for face in [Face::Top, Face::Bottom] {
            let mut on_face = two.clone();
            on_face.operations = on_face
                .operations
                .into_iter()
                .map(|op| op.with_face(face))
                .collect();
            let view = on_face.on_side(face).unwrap();
            assert!(view.stock.sides.is_two());
            let mut surfaces = 0;
            for op in &view.operations {
                let cut = match op {
                    Operation::SurfaceRough(op) => generate_surface_rough(&view, op),
                    Operation::SurfaceFinish(op) => generate_surface_finish(&view, op),
                    _ => continue,
                };
                let (toolpath, _) = cut.unwrap_or_else(|e| {
                    panic!("{} in the {} view, {flip:?}: {e}", op.id(), face.as_str())
                });
                assert!(!toolpath.moves.is_empty(), "{}", op.id());
                surfaces += 1;
            }
            assert_eq!(surfaces, 2);
        }
    }
}

/// A generator cuts from above, and a bottom-side operation is cut from
/// above only in its side's view, where it is on the top. One that
/// still says bottom was taken from the project as drawn: every
/// generator, the two surface ones among them, refuses it by name, in a
/// project with one side or two, and never cuts it into the top face
/// unmirrored (S30).
#[test]
fn a_bottom_side_operation_is_cut_only_from_its_view() {
    let one = project();
    let mut two = project();
    two.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    for project in [&one, &two] {
        let mut kinds = 0;
        for (kind, refused) in refusals(project, Face::Bottom) {
            assert!(
                matches!(refused, Some(CamError::NotASideView { .. })),
                "{kind}: {refused:?}"
            );
            kinds += 1;
        }
        assert_eq!(kinds, 12);
    }
    let message = refusals(&one, Face::Bottom)[0]
        .1
        .clone()
        .unwrap()
        .to_string();
    assert_eq!(
        message,
        "operation `o1` is on the bottom side and was not given as its side's view has it; it is cut from the bottom side's view of the project, and nothing was produced"
    );
}

/// No generator knows of sides: given a side's view of a two-sided
/// project, where every operation is on the top, none refuses it for
/// its sides, for either flip and for the view of either face.
#[test]
fn every_generator_cuts_a_side_view() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        let mut two = project();
        two.stock.sides = Sides::Two { flip };
        for face in [Face::Top, Face::Bottom] {
            // The project's own operations on that side, so its view
            // has them.
            let mut on_face = two.clone();
            on_face.operations = on_face
                .operations
                .into_iter()
                .map(|op| op.with_face(face))
                .collect();
            let view = on_face.on_side(face).unwrap();
            for (kind, refused) in refusals(&view, Face::Top) {
                assert!(
                    !matches!(refused, Some(CamError::NotASideView { .. })),
                    "{kind}, the {} view, {flip:?}: {refused:?}",
                    face.as_str()
                );
                if is_surface(kind) {
                    assert!(refused.is_none(), "{kind}: {refused:?}");
                }
            }
        }
    }
}

/// The refusal is of a bottom-side operation alone: with one side and
/// every operation on the top, no generator says it.
#[test]
fn a_one_sided_project_is_not_refused() {
    for (kind, refused) in refusals(&project(), Face::Top) {
        assert!(
            !matches!(refused, Some(CamError::NotASideView { .. })),
            "{kind}: {refused:?}"
        );
    }
}
