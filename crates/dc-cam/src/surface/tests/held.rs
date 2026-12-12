// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A part cut from two sides is never left loose
//! (`docs/specs/phase-7/two-sided.md`, capability 164, acceptance 201,
//! S29; `docs/specs/phase-7/two-sided-design.md`, "The part is never
//! left loose" and "Test plan → Never loose (slice 30)").
//!
//! `holding` is asked of the three two-faced shapes in their stocks,
//! both ways the stock is turned over, with a rough and a finish a
//! side, each to the model's edge: `tr` and `tf` on the top, `br` and
//! `bf` on the bottom, in that order, which is the cut order. A false
//! "held" is the dangerous answer, so each kind of hold is shown beside
//! the nearest thing that is not one.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code reports failure by panicking"
)]

use super::sides::{FACES, FLIPS, Sided, ball, lens, rough_to_edge, spoon, to_edge};
use super::tabs::{Tabbed, tabbed_ball, tabbed_lens, tabbed_spoon};
use super::{bare_project, mesh_model, place};
use crate::surface::{
    Beside, HOLD_LEAST_MM, Held, Holding, ONE_PLACE_SHARE, Surface, holding, loose_parts,
};
use crate::{CamError, Warning, WarningCode};
use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Polyline, Transform, Vec2, Vertex};
use dc_project::Depth;
use dc_project::test_support::{sample_drill, sample_pocket, sample_project};
use dc_project::{
    Boundary, DrillOp, Face, Flip, InstanceId, Operation, OperationId, PlacedTab, PocketOp,
    ProfileOp, Project, Side, Sides, SurfaceFinishOp, SurfaceRoughOp, TabId, TabShape, ToolId,
};
use std::time::Instant;

fn rough(id: &str, face: Face, past_edge_mm: f64) -> Operation {
    Operation::SurfaceRough(SurfaceRoughOp {
        id: OperationId::new(id),
        face,
        ..rough_to_edge(past_edge_mm)
    })
}

fn finish(id: &str, face: Face, past_edge_mm: f64) -> Operation {
    Operation::SurfaceFinish(SurfaceFinishOp {
        id: OperationId::new(id),
        face,
        ..to_edge("t2", 0.5, past_edge_mm)
    })
}

/// `project` with a rough and a finish a side, each to the model's
/// edge and that far past the edge line.
fn job(project: &Project, past_top_mm: f64, past_bottom_mm: f64) -> Project {
    let mut project = project.clone();
    project.operations = vec![
        rough("tr", Face::Top, past_top_mm),
        finish("tf", Face::Top, past_top_mm),
        rough("br", Face::Bottom, past_bottom_mm),
        finish("bf", Face::Bottom, past_bottom_mm),
    ];
    project
}

/// How the one model of `project` is held. A part of drawn shapes some
/// tests cut round it is asked too (twins-and-through capability 223),
/// and is left out here.
fn held(project: &Project) -> Holding {
    let all: Vec<Holding> = holding(project)
        .unwrap()
        .into_iter()
        .filter(|h| h.part == super::super::Part::Model)
        .collect();
    let [one] = &all[..] else {
        panic!("one model is asked: {all:?}");
    };
    one.clone()
}

fn freed_by(holding: &Holding) -> Option<&str> {
    holding.freed_by.as_ref().map(OperationId::as_str)
}

fn three(flip: Flip) -> Vec<Sided> {
    vec![lens(flip), ball(flip), spoon(flip)]
}

fn three_tabbed(flip: Flip) -> Vec<(Tabbed, usize)> {
    vec![
        (tabbed_lens(flip), 3),
        (tabbed_ball(flip), 4),
        (tabbed_spoon(flip), 4),
    ]
}

/// A Profile of `s` through the stock from `face`, outside, with `t1`.
fn profile(id: &str, face: Face, depth_mm: f64) -> ProfileOp {
    let Some(Operation::Profile(sample)) = sample_project().operations.first().cloned() else {
        panic!("the sample's first operation is a Profile");
    };
    ProfileOp {
        id: OperationId::new(id),
        targets: vec![InstanceId::new("s")],
        tool: ToolId::new("t1"),
        side: Side::Outside,
        depth: Some(Depth::Mm(depth_mm)),
        tabs: None,
        face,
        ..sample
    }
}

/// A Profile's tab on `s`, `at` of the way round the ball's outline.
fn profile_tab(sided: &Sided, id: &str, at: f64, face: Face, height_mm: f64) -> PlacedTab {
    let outline = sided.shape.outline();
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "an index into a few dozen points"
    )]
    let on = outline[(at * outline.len() as f64) as usize % outline.len()];
    PlacedTab {
        id: TabId::new(id),
        instance: InstanceId::new("s"),
        profile: 0,
        x_mm: on.x,
        y_mm: on.y,
        width_mm: 8.0,
        height_mm,
        shape: TabShape::Rect,
        holds_slug: Some(false),
        face,
    }
}

/// Acceptance 201, first half, and S29. With no tab and no skin every
/// shape is loose, either way the stock is turned over, whether the
/// sides meet at the edge line or pass it: nothing joins the model to
/// the stock once the bottom is cut. The operation that frees it is the
/// bottom's rough, which leaves nothing above the edge line here; a
/// rough that leaves half a millimetre leaves a skin that thick, and
/// then it is the bottom's finish that frees the part. The fin and the
/// fillet a ball leaves at the edge line (0.04 to 0.76 mm, slice 28)
/// hold nothing.
#[test]
fn no_tab_and_no_skin_is_loose_and_names_the_bottom_rough() {
    let started = Instant::now();
    for flip in FLIPS {
        for sided in three(flip) {
            for past_mm in [0.0, 1.0] {
                let case = format!("{} {flip:?}, {past_mm} past", sided.name);
                let project = job(&sided.project, past_mm, past_mm);
                let found = held(&project);
                assert_eq!(found.verdict, Held::Loose, "{case}: {found:?}");
                assert_eq!(found.held, [], "{case}");
                assert_eq!(freed_by(&found), Some("br"), "{case}");
                assert_eq!(found.instance, InstanceId::new("s"), "{case}");
                assert!(found.perimeter_mm > 50.0, "{case}: {found:?}");
                let errors = loose_parts(&project).unwrap();
                let [CamError::PartLoose { op, instance, .. }] = &errors[..] else {
                    panic!("{case}: {errors:?}");
                };
                assert_eq!((op.as_str(), instance.as_str()), ("br", "s"), "{case}");
                assert_eq!(found.on_one_tab(), None, "{case}");
            }
            // A rough that leaves a skin over the edge line.
            let mut project = job(&sided.project, 0.0, 0.0);
            for op in &mut project.operations {
                if let Operation::SurfaceRough(rough) = op {
                    rough.leave_axial_mm = 0.5;
                }
            }
            let found = held(&project);
            assert_eq!(found.verdict, Held::Loose, "{}: {found:?}", sided.name);
            assert_eq!(freed_by(&found), Some("bf"), "{}", sided.name);
        }
    }
    let message =
        loose_parts(&job(&ball(Flip::LeftToRight).project, 0.0, 0.0)).unwrap()[0].to_string();
    assert_eq!(
        message,
        "operation `br`: this cut would leave `s` loose: add tabs round it, or leave a skin (nothing would join the model of instance `s` to the stock once both sides are cut)"
    );
    println!("no tab, no skin: {:.1?}", started.elapsed());
}

/// The shapes with slice 29's tabs are held at each of them, and by
/// nothing else: as many stretches as tabs, each no longer than its tab
/// is wide and long enough to hold, and nothing frees the part.
#[test]
fn the_tabs_hold_each_shape_at_every_tab() {
    let started = Instant::now();
    for flip in FLIPS {
        for (tabbed, tabs) in three_tabbed(flip) {
            let sided = &tabbed.sided;
            for past_mm in [0.0, 1.0] {
                let case = format!("{} {flip:?}, {past_mm} past", sided.name);
                let project = job(&sided.project, past_mm, past_mm);
                let found = held(&project);
                assert_eq!(found.verdict, Held::Places(tabs), "{case}: {found:?}");
                assert_eq!(found.freed_by, None, "{case}");
                assert_eq!(loose_parts(&project).unwrap(), [], "{case}");
                assert_eq!(found.on_one_tab(), None, "{case}");
                let width_mm = sided.project.model_tabs[0].width_mm;
                for (from_mm, to_mm) in &found.held {
                    let long_mm = to_mm - from_mm;
                    assert!(
                        // Along an outline that bends inward a bar's
                        // width is a longer stretch.
                        long_mm >= HOLD_LEAST_MM && long_mm <= width_mm + 1.0,
                        "{case}: a tab {width_mm} mm wide holds along {long_mm} mm"
                    );
                }
            }
        }
    }
    println!("tabbed: {:.1?}", started.elapsed());
}

/// Acceptance 201, second half. One tab holds the ball in one place,
/// which is a warning and no error; two hold it in two, with nothing
/// said.
#[test]
fn one_tab_is_one_place() {
    for flip in FLIPS {
        let tabbed = Tabbed::new(ball(flip), &[0.28], 6.0, 6.0);
        let project = job(&tabbed.sided.project, 0.0, 0.0);
        let found = held(&project);
        assert_eq!(found.verdict, Held::OnePlace, "{flip:?}: {found:?}");
        assert_eq!(found.freed_by, None, "{flip:?}");
        assert_eq!(loose_parts(&project).unwrap(), [], "{flip:?}");
        let Some(Warning::PartOnOneTab {
            instance, held_mm, ..
        }) = found.on_one_tab()
        else {
            panic!("{flip:?}: {found:?}");
        };
        assert_eq!(instance, InstanceId::new("s"));
        assert!((HOLD_LEAST_MM..=6.6).contains(&held_mm), "{held_mm}");
        assert!(held_mm < ONE_PLACE_SHARE * found.perimeter_mm);
        assert_eq!(
            found.on_one_tab().unwrap().code(),
            WarningCode::PartOnOneTab
        );
    }
}

#[test]
fn two_tabs_are_two_places() {
    for flip in FLIPS {
        let tabbed = Tabbed::new(ball(flip), &[0.28, 0.78], 6.0, 6.0);
        let found = held(&job(&tabbed.sided.project, 0.0, 0.0));
        assert_eq!(found.verdict, Held::Places(2), "{flip:?}: {found:?}");
        assert_eq!(found.on_one_tab(), None, "{flip:?}");
        // Two tabs nearer than a stretch must be long are one place.
        let tabbed = Tabbed::new(ball(flip), &[0.28, 0.38], 6.0, 6.0);
        let found = held(&job(&tabbed.sided.project, 0.0, 0.0));
        assert_eq!(found.verdict, Held::OnePlace, "{flip:?}: {found:?}");
    }
}

/// A side that stops short of the edge line leaves a skin: with both
/// sides 1 mm short the band of 2 mm (acceptance 199) holds every shape
/// all round, and nothing is loose. The skin holds when it is 0.2 mm or
/// more: two sides 0.15 mm short leave 0.3 mm, which holds; 0.05 mm
/// short leave 0.1 mm, which does not. And one side short is enough.
#[test]
fn a_negative_past_the_edge_line_is_a_skin_all_round() {
    for flip in FLIPS {
        for sided in three(flip) {
            let case = format!("{} {flip:?}", sided.name);
            let found = held(&job(&sided.project, -1.0, -1.0));
            assert_eq!(found.verdict, Held::AllRound, "{case}: {found:?}");
            assert_eq!(found.freed_by, None, "{case}");
            assert_eq!(found.held.len(), 1, "{case}");
            let found = held(&job(&sided.project, 0.0, -1.0));
            assert_eq!(found.verdict, Held::AllRound, "{case}: {found:?}");
        }
        // The ball's edge line is level and read to a thousandth.
        let sided = ball(flip);
        let found = held(&job(&sided.project, -0.15, -0.15));
        assert_eq!(found.verdict, Held::AllRound, "{flip:?}: {found:?}");
        let found = held(&job(&sided.project, -0.05, -0.05));
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("br"), "{flip:?}");
        // A skin under one side's cut that the other side cuts into.
        let found = held(&job(&sided.project, -1.0, 1.0));
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
    }
}

/// A tab holds by its web and its length: thinner than 0.2 mm, or
/// along less than 2 mm of the outline, it holds nothing and the part
/// is loose, however many there are. Just over both, it holds.
#[test]
fn a_tab_thinner_than_the_skin_holds_nothing() {
    for flip in FLIPS {
        for (width_mm, thickness_mm, holds) in [
            (6.0, 0.15, false),
            (6.0, 0.3, true),
            (1.5, 6.0, false),
            (1.0, 6.0, false),
            (3.0, 6.0, true),
        ] {
            let tabbed = Tabbed::new(
                ball(flip),
                &[0.03, 0.28, 0.53, 0.78],
                width_mm,
                thickness_mm,
            );
            let found = held(&job(&tabbed.sided.project, 0.0, 0.0));
            let case = format!("{flip:?}, {width_mm} wide, {thickness_mm} thick: {found:?}");
            if holds {
                assert_eq!(found.verdict, Held::Places(4), "{case}");
            } else {
                assert_eq!(found.verdict, Held::Loose, "{case}");
                assert_eq!(freed_by(&found), Some("br"), "{case}");
            }
        }
    }
}

/// Beside a cut of the whole stock there is no standing stock for a tab
/// to reach: the tabs hold nothing, from whichever side the whole stock
/// is cut, and the operation that cuts the whole stock is the one named
/// (from the top too: what is left then is the model on a sheet, joined
/// to no stock that stands).
#[test]
fn a_tab_beside_a_whole_stock_cut_holds_nothing() {
    for flip in FLIPS {
        let tabbed = tabbed_ball(flip);
        for (whole, frees) in [("bf", "bf"), ("tf", "tf")] {
            let mut project = job(&tabbed.sided.project, 0.0, 0.0);
            for op in &mut project.operations {
                if let Operation::SurfaceFinish(finish) = op
                    && finish.id.as_str() == whole
                {
                    finish.boundary = Boundary::WholeStock;
                }
            }
            let found = held(&project);
            assert_eq!(found.verdict, Held::Loose, "{flip:?} {whole}: {found:?}");
            assert_eq!(freed_by(&found), Some(frees), "{flip:?} {whole}");
        }
    }
}

/// A Profile does not know a model's tab: one cut through the stock
/// round the model cuts through its tabs, and frees it. Listed on the
/// top, it frees the part before the stock is turned over, and is the
/// operation named; the part must be held after every operation, not
/// only the last.
#[test]
fn a_profile_through_a_tab_frees_the_part() {
    for flip in FLIPS {
        let tabbed = tabbed_ball(flip);
        let thickness_mm = tabbed.sided.thickness_mm;
        let mut project = job(&tabbed.sided.project, 0.0, 0.0);
        project.operations.push(Operation::Profile(profile(
            "pb",
            Face::Bottom,
            thickness_mm,
        )));
        let found = held(&project);
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("pb"), "{flip:?}");

        let mut project = job(&tabbed.sided.project, 0.0, 0.0);
        project.operations.insert(
            1,
            Operation::Profile(profile("pt", Face::Top, thickness_mm)),
        );
        let found = held(&project);
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("pt"), "{flip:?}");

        // Disabled, it cuts nothing.
        for op in &mut project.operations {
            if let Operation::Profile(profile) = op {
                profile.enabled = false;
            }
        }
        assert_eq!(held(&project).verdict, Held::Places(4), "{flip:?}");
    }
}

/// Acceptance 201's skin under a Profile, on a part cut by Profiles
/// from both sides: the top's stops 1 mm above the bed and the bottom's
/// goes half a millimetre in, so half a millimetre is left all round,
/// and holds. A bottom cut 0.9 mm deep leaves 0.1 mm, which does not,
/// and the bottom's Profile is named.
#[test]
fn an_onion_skin_under_a_profile_holds() {
    for flip in FLIPS {
        let sided = ball(flip);
        let thickness_mm = sided.thickness_mm;
        for (bottom_mm, holds) in [(0.5, true), (0.9, false)] {
            let mut project = sided.project.clone();
            project.operations = vec![
                Operation::Profile(profile("pt", Face::Top, thickness_mm - 1.0)),
                Operation::Profile(profile("pb", Face::Bottom, bottom_mm)),
            ];
            let found = held(&project);
            if holds {
                assert_eq!(found.verdict, Held::AllRound, "{flip:?}: {found:?}");
            } else {
                assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
                assert_eq!(freed_by(&found), Some("pb"), "{flip:?}");
            }
        }
    }
}

/// A Profile's own tabs hold a part it cuts through: with two, on the
/// side the Profile is on, the part is held in two places; with none it
/// is loose as soon as that Profile is cut. A tab of the other side's
/// is no tab of this Profile's, and holds nothing. A tab lower than the
/// other side cuts in is cut away.
#[test]
fn a_tabbed_through_profile_holds_and_an_untabbed_one_does_not() {
    for flip in FLIPS {
        let sided = ball(flip);
        let thickness_mm = sided.thickness_mm;
        let with = |tabs_on: Face, height_mm: f64, bottom_mm: f64| {
            let mut project = sided.project.clone();
            project.operations = vec![
                Operation::Profile(profile("pt", Face::Top, thickness_mm)),
                Operation::Profile(profile("pb", Face::Bottom, bottom_mm)),
            ];
            project.tabs = vec![
                profile_tab(&sided, "a", 0.1, tabs_on, height_mm),
                profile_tab(&sided, "b", 0.6, tabs_on, height_mm),
            ];
            project
        };
        // Tabs 3 mm high on the top's through cut; the bottom's cut is
        // 1 mm deep at the other face.
        let found = held(&with(Face::Top, 3.0, 1.0));
        assert_eq!(found.verdict, Held::Places(2), "{flip:?}: {found:?}");
        assert_eq!(found.freed_by, None, "{flip:?}");
        for (from_mm, to_mm) in &found.held {
            assert!((7.0..=8.6).contains(&(to_mm - from_mm)), "{found:?}");
        }

        let mut bare = with(Face::Top, 3.0, 1.0);
        bare.tabs.clear();
        let found = held(&bare);
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("pt"), "{flip:?}");

        // The same tabs said to be the bottom side's: the top's Profile
        // does not rise over them.
        let found = held(&with(Face::Bottom, 3.0, 1.0));
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("pt"), "{flip:?}");

        // In the wood a top side tab is at the bed, from 0 to 3 mm; a
        // bottom side cut 2.9 mm deep leaves 0.1 mm of it.
        let found = held(&with(Face::Top, 3.0, 2.9));
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("pb"), "{flip:?}");
    }
}

/// Surfacing both sides to the edge line and then cutting the part out
/// with a Profile and its tabs leaves the part loose: a Profile's tab
/// stands at one face, where the other side's surface operations, which
/// do not know it, have cut the stock away down to the edge line. It is
/// refused; a model's own tabs, which both sides leave, are what holds
/// such a part.
#[test]
fn a_profiles_tabs_do_not_outlast_surfacing_from_the_other_side() {
    for flip in FLIPS {
        let sided = ball(flip);
        let mut project = job(&sided.project, 0.0, 0.0);
        project.operations.push(Operation::Profile(profile(
            "pb",
            Face::Bottom,
            sided.thickness_mm,
        )));
        project.tabs = vec![
            profile_tab(&sided, "a", 0.1, Face::Bottom, 3.0),
            profile_tab(&sided, "b", 0.6, Face::Bottom, 3.0),
        ];
        let found = held(&project);
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("br"), "{flip:?}");
    }
}

/// Surfacing both sides and then cutting the part out with a Profile
/// and its tabs, done so that it holds. Both sides stop 1 mm short of
/// the ball's edge line (13 mm, in a block 26 mm thick), which leaves a
/// skin from 12 to 14 mm; a Profile through the stock cuts the skin away
/// all round but at its tabs. A Profile's tab stands at the face its
/// side cuts towards, from either side: with no tab the Profile frees
/// the part; a tab 3 mm high stands where the other side's surfaces have
/// cut the stock away, and holds nothing; one 12.1 mm high reaches
/// 0.1 mm into the skin, which is too thin; one 14 mm high holds.
#[test]
fn a_profiles_tabs_hold_where_they_reach_into_a_skin() {
    for flip in FLIPS {
        let sided = ball(flip);
        for face in FACES {
            for (height_mm, holds) in [
                (None, false),
                (Some(3.0), false),
                (Some(12.1), false),
                (Some(14.0), true),
            ] {
                let mut project = job(&sided.project, -1.0, -1.0);
                let at = match face {
                    Face::Top => 2,
                    Face::Bottom => 4,
                };
                project.operations.insert(
                    at,
                    Operation::Profile(profile("p", face, sided.thickness_mm)),
                );
                if let Some(height_mm) = height_mm {
                    project.tabs = vec![
                        profile_tab(&sided, "a", 0.1, face, height_mm),
                        profile_tab(&sided, "b", 0.6, face, height_mm),
                    ];
                }
                let case = format!("{flip:?}, {face:?}, tabs {height_mm:?}");
                let found = held(&project);
                if holds {
                    assert_eq!(found.verdict, Held::Places(2), "{case}: {found:?}");
                    assert_eq!(loose_parts(&project).unwrap(), [], "{case}");
                } else {
                    assert_eq!(found.verdict, Held::Loose, "{case}: {found:?}");
                    // A top Profile's low tabs hold until the bottom's
                    // rough cuts them away to the skin; a bottom one's
                    // stand where the top has cut already, so it is the
                    // Profile that frees the part, as with no tab.
                    let frees = match (face, height_mm) {
                        (Face::Top, Some(_)) => "br",
                        _ => "p",
                    };
                    assert_eq!(freed_by(&found), Some(frees), "{case}");
                }
            }
        }
    }
}

/// A model whose outline has a hole is asked round its outer edge only:
/// whatever is cut in the hole is cut inside the part and joins it to
/// no standing stock. With no tab the ball with a hole is loose as the
/// ball is, with the four tabs it is held at each as the ball is, and a
/// tab on the hole's edge is never a hold: it cannot be read, which
/// stops export.
#[test]
fn a_model_with_a_hole_is_held_by_its_outer_edge() {
    let hole = || {
        Polyline::new(
            (0..24)
                .map(|k| {
                    let angle = f64::from(k) / 24.0 * std::f64::consts::TAU;
                    Vertex::line(30.0 + 3.0 * angle.cos(), 30.0 + 3.0 * angle.sin())
                })
                .collect(),
            true,
        )
    };
    let with_hole = |project: &mut Project| {
        for definition in project.definitions.values_mut() {
            if definition.model.is_some() {
                definition.profiles.push(hole());
            }
        }
    };
    for flip in FLIPS {
        let mut sided = ball(flip);
        with_hole(&mut sided.project);
        let found = held(&job(&sided.project, 0.0, 0.0));
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("br"), "{flip:?}");

        let tabbed = Tabbed::new(sided, &[0.03, 0.28, 0.53, 0.78], 6.0, 6.0);
        let project = job(&tabbed.sided.project, 0.0, 0.0);
        let found = held(&project);
        assert_eq!(found.verdict, Held::Places(4), "{flip:?}: {found:?}");

        // Only a tab on the hole's edge.
        let mut inside = project.clone();
        inside.model_tabs.truncate(1);
        let tab = &mut inside.model_tabs[0];
        tab.profile = 1;
        (tab.x_mm, tab.y_mm) = (33.0, 30.0);
        tab.width_mm = 3.0;
        // It is refused: the hole's edge has no edge line beside it.
        let refused = holding(&inside);
        assert!(
            matches!(refused, Err(CamError::SurfaceModelTab { .. })),
            "{flip:?}: {refused:?}"
        );
        assert!(loose_parts(&inside).is_err());
    }
}

/// A Pocket that has the model as an island cuts round it: from the
/// top to 1 mm above the bed, with a bottom Profile half a millimetre
/// in, a skin holds; cut through, nothing does.
#[test]
fn a_pocket_round_the_model_is_counted() {
    let sided = ball(Flip::LeftToRight);
    let thickness_mm = sided.thickness_mm;
    let with = |depth_mm: f64| {
        let mut project = sided.project.clone();
        super::place(
            &mut project,
            "frame",
            None,
            vec![Polyline::rect(Point::new(10.0, 10.0), 40.0, 40.0)],
            Transform::IDENTITY,
            None,
        );
        project.operations = vec![
            Operation::Pocket(PocketOp {
                id: OperationId::new("pk"),
                targets: vec![InstanceId::new("frame"), InstanceId::new("s")],
                depth: Some(Depth::Mm(depth_mm)),
                ..sample_pocket()
            }),
            Operation::Profile(profile("pb", Face::Bottom, 0.5)),
        ];
        project
    };
    let found = held(&with(thickness_mm - 1.0));
    assert_eq!(found.verdict, Held::AllRound, "{found:?}");
    let found = held(&with(thickness_mm));
    assert_eq!(found.verdict, Held::Loose, "{found:?}");
    assert_eq!(freed_by(&found), Some("pk"));
}

/// Two lenses in one stock, 10 mm apart, cut by the same four
/// operations. With no tab both are loose. With two tabs each that
/// reach the stock, both are held. A tab that runs from one model to
/// the other is not counted as holding the model it is on: it reaches
/// a model, not the stock, so a model whose only tab is such a one is
/// called loose though its neighbour is held (the check errs here). The
/// tab's bar ends at the neighbour (`model_tab::meets_mm`): it holds the
/// neighbour from neither side, so the neighbour is held by its own two
/// tabs, and with none of its own it is loose too. (Until the 7.7 exit
/// audit's fix the bar ran on past the neighbour and this test counted
/// the stock beyond as holding it in a third place: S29's side-by-side
/// case, where a by-area rough cut that bar.)
#[test]
fn a_tab_between_two_models_holds_neither() {
    let shape = shapes::lens(14.0, 6.0, 3.0, 48, 8);
    let outline = || {
        Polyline::new(
            shape
                .outline()
                .iter()
                .map(|p| Vertex::line(p.x, p.y))
                .collect(),
            true,
        )
    };
    let mut project = bare_project(110.0, 60.0, 15.0);
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    project.models.push(mesh_model("m1", shape.mesh()));
    for (instance, x_mm) in [("s", 34.0), ("s2", 72.0)] {
        place(
            &mut project,
            instance,
            Some("m1"),
            vec![outline()],
            Transform::translate(x_mm, 30.0),
            Some((3.0, 12.0)),
        );
    }
    let mut project = job(&project, 0.0, 0.0);
    for op in &mut project.operations {
        let both = vec![InstanceId::new("s"), InstanceId::new("s2")];
        match op {
            Operation::SurfaceRough(rough) => rough.targets = both,
            Operation::SurfaceFinish(finish) => finish.targets = both,
            _ => {}
        }
    }
    let verdicts = |project: &Project| -> Vec<Held> {
        holding(project)
            .unwrap()
            .iter()
            .map(|h| h.verdict)
            .collect()
    };
    assert_eq!(verdicts(&project), [Held::Loose, Held::Loose]);
    // An error for each, on the bottom's rough.
    let named: Vec<(String, String)> = loose_parts(&project)
        .unwrap()
        .iter()
        .map(|e| match e {
            CamError::PartLoose { op, instance, .. } => (op.to_string(), instance.to_string()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        named,
        [("br".into(), "s".into()), ("br".into(), "s2".into())]
    );

    // A tab at a point of an instance's outline, in its own space.
    let tab = |id: &str, instance: &str, x_mm: f64, y_mm: f64| dc_project::ModelTab {
        id: TabId::new(id),
        instance: InstanceId::new(instance),
        profile: 0,
        x_mm,
        y_mm,
        width_mm: 5.0,
        thickness_mm: 4.0,
        shape: dc_project::TabShape::Rect,
    };
    // Up and down from each: to the stock.
    let outward = [
        tab("a", "s", 0.0, 14.0),
        tab("b", "s", 0.0, -14.0),
        tab("c", "s2", 0.0, 14.0),
        tab("d", "s2", 0.0, -14.0),
    ];
    let mut held_both = project.clone();
    held_both.model_tabs = outward.to_vec();
    assert_eq!(verdicts(&held_both), [Held::Places(2), Held::Places(2)]);

    // From the first towards the second, and nothing else on the first.
    let mut between = project.clone();
    between.model_tabs = vec![
        tab("a", "s", 14.0, 0.0),
        tab("c", "s2", 0.0, 14.0),
        tab("d", "s2", 0.0, -14.0),
    ];
    assert_eq!(verdicts(&between), [Held::Loose, Held::Places(2)]);
    // The neighbour with no tab of its own: nothing holds it.
    between.model_tabs.truncate(1);
    assert_eq!(verdicts(&between), [Held::Loose, Held::Loose]);
}

/// The check is of a model both sides cut round, in a project cut from
/// two sides. One side's operations alone are `surface_frees_model`'s,
/// a warning as it was; and a project with one side is asked nothing.
#[test]
fn one_side_alone_is_not_this_checks() {
    let sided = ball(Flip::LeftToRight);
    let both = job(&sided.project, 0.0, 0.0);
    for face in [Face::Top, Face::Bottom] {
        let mut project = both.clone();
        project.operations.retain(|op| op.face() == face);
        assert_eq!(holding(&project).unwrap(), [], "{face:?}");
        assert_eq!(loose_parts(&project).unwrap(), []);
    }
    // The bottom's operations disabled are no operations.
    let mut project = both.clone();
    for op in &mut project.operations {
        if let Operation::SurfaceRough(rough) = op
            && rough.face == Face::Bottom
        {
            rough.enabled = false;
        }
        if let Operation::SurfaceFinish(finish) = op
            && finish.face == Face::Bottom
        {
            finish.enabled = false;
        }
    }
    assert_eq!(holding(&project).unwrap(), []);

    let mut one = both;
    one.stock.sides = Sides::One;
    assert_eq!(holding(&one).unwrap(), []);
}

/// An operation that cannot be read is an error, never "held".
#[test]
fn an_operation_that_cannot_be_read_is_an_error() {
    let sided = ball(Flip::LeftToRight);
    let mut project = job(&sided.project, 0.0, 0.0);
    if let Some(Operation::SurfaceFinish(finish)) = project.operations.last_mut() {
        finish.tool = ToolId::new("gone");
    }
    assert!(matches!(
        holding(&project),
        Err(CamError::UnknownTool { .. })
    ));
    assert!(loose_parts(&project).is_err());
}

/// `Surface::left_beside` at a point of the ball's outline: beside the
/// ball the cut goes to the edge line, at a tab to the tab's top, and
/// off the stock nothing is there.
#[test]
fn what_a_surface_leaves_beside_its_model() {
    let tabbed = tabbed_ball(Flip::LeftToRight);
    let project = job(&tabbed.sided.project, 0.0, 0.0);
    let Some(Operation::SurfaceFinish(op)) = project.operations.get(1) else {
        panic!("the top finish");
    };
    let surface = Surface::of_finish(&project, op).unwrap();
    let centre = Point::new(30.0, 30.0);
    let at = |turn: f64| {
        let angle = turn * std::f64::consts::TAU;
        let out = Vec2::new(angle.cos(), angle.sin());
        surface.left_beside(
            Point::new(centre.x + 10.0 * out.x, centre.y + 10.0 * out.y),
            out,
        )
    };
    // Tabs at 0.03, 0.28, 0.53 and 0.78 of the way round, 6 mm thick
    // about the equator at 13 mm.
    let Beside::CutTo { z_mm } = at(0.15) else {
        panic!("{:?}", at(0.15));
    };
    assert!((z_mm - 13.0).abs() < 0.01, "{z_mm}");
    let Beside::CutTo { z_mm } = at(0.28) else {
        panic!("{:?}", at(0.28));
    };
    assert!((z_mm - 16.0).abs() < 0.01, "{z_mm}");
    assert_eq!(
        surface.left_beside(Point::new(-5.0, 30.0), Vec2::new(-1.0, 0.0)),
        Beside::OffStock
    );
    assert_eq!(
        surface.left_beside(centre, Vec2::new(1.0, 0.0)),
        Beside::Notch
    );
}

/// Stock is joined to the remainder only across cells whose spans
/// share 0.2 mm of height. A row of three cells: the first, a seed,
/// standing from the bed to 13 mm; the second from `from_mm` to the
/// top; the third whole. Joined while the first two overlap by 0.2 mm
/// or more, and not when they overlap by less, or not at all, although
/// neither cell is thin. A cell of a model is never passed through, and
/// a thin one neither.
#[test]
fn cells_that_do_not_share_a_web_are_not_joined() {
    use crate::surface::held::reached_from;
    for (from_mm, joined) in [(12.0, true), (12.75, true), (12.85, false), (23.0, false)] {
        let spans = [(0.0, 13.0), (from_mm, 26.0), (0.0, 26.0)];
        let reached = reached_from(3, &spans, &[true; 3], &[true, false, false]);
        assert_eq!(reached, [true, joined, joined], "from {from_mm} mm");
    }
    let spans = [(0.0, 26.0), (0.0, 26.0), (0.0, 26.0)];
    let reached = reached_from(3, &spans, &[true, false, true], &[true, false, false]);
    assert_eq!(reached, [true, false, false]);
    let spans = [(0.0, 26.0), (13.0, 13.1), (0.0, 26.0)];
    let reached = reached_from(3, &spans, &[true; 3], &[true, false, false]);
    assert_eq!(reached, [true, false, false]);
}

/// The ball with model tabs 6 mm thick about its equator, `width_mm`
/// wide, at `places` of the way round, in a block 100 × 100 × 26 mm with
/// the ball's centre at (50, 50), cut by a rough and a finish a side to
/// its edge: room round it for shapes the operations do not reach.
fn ball_in_room(flip: Flip, places: &[f64], width_mm: f64) -> Project {
    let tabbed = Tabbed::new(ball(flip), places, width_mm, 6.0);
    let mut project = job(&tabbed.sided.project, 0.0, 0.0);
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 100.0;
    for instance in &mut project.instances {
        instance.transform = Transform::translate(20.0, 20.0);
    }
    project
}

/// A drawn rectangle `frame`, from `min` `width_mm` × `height_mm`.
fn draw(project: &mut Project, name: &str, min: Point, width_mm: f64, height_mm: f64) {
    place(
        project,
        name,
        None,
        vec![Polyline::rect(min, width_mm, height_mm)],
        Transform::IDENTITY,
        None,
    );
}

/// A Profile through the stock from `face`, outside, with `t1`, of
/// `target`.
fn profile_of(id: &str, face: Face, target: &str, depth_mm: f64) -> Operation {
    Operation::Profile(ProfileOp {
        targets: vec![InstanceId::new(target)],
        ..profile(id, face, depth_mm)
    })
}

/// A Profile's tab on the drawn rectangle `target`, at `(x_mm, y_mm)`.
fn rect_tab(id: &str, target: &str, at: Point, face: Face, height_mm: f64) -> PlacedTab {
    PlacedTab {
        id: TabId::new(id),
        instance: InstanceId::new(target),
        profile: 0,
        x_mm: at.x,
        y_mm: at.y,
        width_mm: 8.0,
        height_mm,
        shape: TabShape::Rect,
        holds_slug: Some(false),
        face,
    }
}

/// The question the design left open (open question 8): a drawn
/// outline round the model, profiled through, frees everything inside
/// it, the model with its model tabs and the stock they reach. The
/// model's tabs are good, and the Profile names no model, yet the part
/// is loose, freed by that Profile, from either side. With two tabs of
/// the Profile's own the island stays joined to the stock round it, and
/// the model is held at its four tabs again.
#[test]
fn a_drawn_outline_profiled_through_frees_the_model_inside_it() {
    for flip in FLIPS {
        let tabbed = ball_in_room(flip, &[0.03, 0.28, 0.53, 0.78], 6.0);
        assert_eq!(held(&tabbed).verdict, Held::Places(4), "{flip:?}");
        for face in FACES {
            let case = format!("{flip:?}, the frame cut from the {face:?}");
            let mut project = tabbed.clone();
            draw(&mut project, "frame", Point::new(15.0, 15.0), 70.0, 70.0);
            project
                .operations
                .push(profile_of("pf", face, "frame", 26.0));
            let found = held(&project);
            assert_eq!(found.verdict, Held::Loose, "{case}: {found:?}");
            assert_eq!(freed_by(&found), Some("pf"), "{case}");
            let errors = loose_parts(&project).unwrap();
            // The model, and the frame itself, a part of drawn shapes
            // (twins-and-through capability 223), each freed by the frame's
            // Profile.
            assert!(
                matches!(&errors[..], [
                    CamError::PartLoose { op, .. },
                    CamError::ShapeLoose { op: frame, .. },
                ] if op.as_str() == "pf" && frame.as_str() == "pf"),
                "{case}: {errors:?}"
            );

            project.tabs = vec![
                rect_tab("f1", "frame", Point::new(50.0, 15.0), face, 3.0),
                rect_tab("f2", "frame", Point::new(50.0, 85.0), face, 3.0),
            ];
            let found = held(&project);
            assert_eq!(found.verdict, Held::Places(4), "{case}, tabbed: {found:?}");
            assert_eq!(found.freed_by, None, "{case}, tabbed");
        }
    }
}

/// Cuts on shapes that have nothing to do with the model, across its
/// tabs' bars: a Pocket through the stock east of the ball, across the
/// bar of the tab there, and a Profile through round a rectangle west
/// of it, across the other's. Each alone leaves the ball on one tab;
/// both leave it loose, freed by the later of the two.
#[test]
fn a_cut_across_a_model_tab_frees_what_it_held() {
    for flip in FLIPS {
        let tabbed = ball_in_room(flip, &[0.03, 0.53], 6.0);
        assert_eq!(held(&tabbed).verdict, Held::Places(2), "{flip:?}");
        let mut east = tabbed.clone();
        draw(&mut east, "east", Point::new(63.0, 20.0), 12.0, 60.0);
        east.operations.push(Operation::Pocket(PocketOp {
            id: OperationId::new("pe"),
            targets: vec![InstanceId::new("east")],
            tool: ToolId::new("t1"),
            depth: Some(Depth::Mm(26.0)),
            face: Face::Top,
            ..sample_pocket()
        }));
        assert_eq!(
            held(&east).verdict,
            Held::OnePlace,
            "{flip:?}: {:?}",
            held(&east)
        );

        let mut west = tabbed.clone();
        draw(&mut west, "west", Point::new(22.0, 20.0), 12.0, 60.0);
        west.operations
            .push(profile_of("pw", Face::Bottom, "west", 26.0));
        assert_eq!(
            held(&west).verdict,
            Held::OnePlace,
            "{flip:?}: {:?}",
            held(&west)
        );

        let mut both = east.clone();
        draw(&mut both, "west", Point::new(22.0, 20.0), 12.0, 60.0);
        both.operations
            .push(profile_of("pw", Face::Bottom, "west", 26.0));
        let found = held(&both);
        assert_eq!(found.verdict, Held::Loose, "{flip:?}: {found:?}");
        assert_eq!(freed_by(&found), Some("pw"), "{flip:?}");
    }
}

/// A Drill through a model tab's bar, 4 mm out from the ball: a
/// 6.35 mm hole in a bar 8 mm wide leaves 0.8 mm either side, which
/// holds nothing, and with one in each of the two tabs the ball is
/// loose. The Drill is on the top side, cut while the stock below the
/// edge line still holds the ball all round, so it is the bottom's rough
/// that frees it. A 3.175 mm hole leaves 2.4 mm either side, and both
/// tabs still hold.
#[test]
fn a_drill_through_a_tab_leaves_too_little_to_hold() {
    for flip in FLIPS {
        let tabbed = ball_in_room(flip, &[0.03, 0.53], 8.0);
        for (tool, holds) in [("t1", false), ("t2", true)] {
            let mut project = tabbed.clone();
            let mut holes = Vec::new();
            for (index, tab) in tabbed.model_tabs.iter().enumerate() {
                // The tab's point, in the ball's own space about its
                // centre at (30, 30), and 14 mm out along it.
                let angle = (tab.y_mm - 30.0).atan2(tab.x_mm - 30.0);
                let at = Point::new(50.0 + 14.0 * angle.cos(), 50.0 + 14.0 * angle.sin());
                let name = format!("hole{index}");
                place(
                    &mut project,
                    &name,
                    None,
                    vec![Polyline::circle(at, 1.0)],
                    Transform::IDENTITY,
                    None,
                );
                holes.push(InstanceId::new(name));
            }
            project.operations.push(Operation::Drill(DrillOp {
                id: OperationId::new("dr"),
                targets: holes,
                tool: ToolId::new(tool),
                depth: Some(Depth::Mm(26.0)),
                face: Face::Top,
                allow_tool_wider_than_hole: true,
                ..sample_drill()
            }));
            let found = held(&project);
            let case = format!("{flip:?}, {tool}: {found:?}");
            if holds {
                assert_eq!(found.verdict, Held::Places(2), "{case}");
            } else {
                assert_eq!(found.verdict, Held::Loose, "{case}");
                assert_eq!(freed_by(&found), Some("br"), "{case}");
            }
        }
    }
}

/// An operation of every kind far from the model, in a corner of the
/// block, changes nothing of how it is held.
#[test]
fn an_operation_far_from_the_model_changes_nothing() {
    for flip in FLIPS {
        let tabbed = ball_in_room(flip, &[0.03, 0.28, 0.53, 0.78], 6.0);
        let before = held(&tabbed);
        let mut project = tabbed.clone();
        draw(&mut project, "far", Point::new(82.0, 82.0), 8.0, 8.0);
        project.operations.push(Operation::Pocket(PocketOp {
            id: OperationId::new("pk"),
            targets: vec![InstanceId::new("far")],
            tool: ToolId::new("t1"),
            depth: Some(Depth::Mm(26.0)),
            face: Face::Bottom,
            ..sample_pocket()
        }));
        project
            .operations
            .push(profile_of("pf", Face::Top, "far", 26.0));
        assert_eq!(held(&project), before, "{flip:?}");
    }
}
