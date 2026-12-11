// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of the mirror (`docs/specs/phase-7/two-sided-design.md`, "Test
//! plan → The mirror (slice 25)"; safety rule S30): the two formulas of
//! [`Turn`], the turned project and the side views, each expected value
//! worked out here from the stock's size and never read back from the
//! code under test.

use super::{dcv_files, repo_root};
use crate::model::{
    FeatureDefinition, FeatureInstance, MachineOrigin, Operation, OriginXy, OriginZ, PathPoint,
    Project, StartAt,
};
use crate::model_data::{MeshData, MeshModel, MeshUnits, Model, ModelShape, UpAxis};
use crate::side::{Face, Flip, SideError, Sides, Turn};
use crate::test_support::{
    drawing_project, gradient_bitmap, photo_project, relief_project, sample_bore, sample_engrave,
    sample_inlay, sample_photo_v_carve, sample_pocket, sample_project, sample_tab, sample_v_carve,
    two_sided_project,
};
use crate::{DefinitionId, ModelId, load};
use dc_geometry::{
    Affine3, Contour, Point, Point3, Polyline, Transform, TriMesh, Vertex, as_circle,
    assert_approx_eq,
};
use proptest::prelude::*;
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::Arc;

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

/// What turning twice may be out by, millimetres. `W − (W − x)` rounds
/// twice, each time by at most half a unit in the last place of a number
/// no larger than twice [`dc_geometry::MAX_COORDINATE_MM`] (12 000 mm,
/// whose unit in the last place is 1.8 × 10⁻¹² mm): under 2 × 10⁻¹² mm
/// in all. A thousand times that is still far below anything cut.
const TWICE_MM: f64 = 1e-9;

/// A stock that no formula can get right by accident: three different
/// sizes, none a double of another.
fn stock_100_60_18(flip: Flip) -> Project {
    let mut project = two_sided_project();
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 60.0;
    project.stock.thickness_mm = Some(18.0);
    project.stock.sides = Sides::Two { flip };
    project
}

/// A two-sided project with something of everything the turn maps or
/// must leave alone: the fixture's ball and holes, an operation of every
/// kind on each side, a Profile that starts near a point and an Engrave
/// that enters and leaves near two, a bitmap, a Profile tab a side and
/// the fixture's four model tabs.
fn everything(flip: Flip) -> Project {
    let mut project = stock_100_60_18(flip);
    project.bitmaps.push(gradient_bitmap(12.0, 7.0, 30.0));
    let mut profile = match sample_project().operations.remove(0) {
        Operation::Profile(profile) => profile,
        other => panic!("the sample's operation is a Profile, not {other:?}"),
    };
    profile.id = crate::OperationId::new("p1");
    profile.start = StartAt::Near {
        x_mm: 11.0,
        y_mm: 23.0,
    };
    let mut engrave = sample_engrave();
    engrave.enter = PathPoint::Near {
        x_mm: 70.0,
        y_mm: 5.0,
    };
    engrave.leave = PathPoint::Near {
        x_mm: 3.0,
        y_mm: 41.0,
    };
    let kinds = vec![
        Operation::Profile(profile),
        Operation::Pocket(sample_pocket()),
        Operation::Drill(crate::test_support::sample_drill()),
        Operation::Bore(sample_bore()),
        Operation::Engrave(engrave),
        Operation::VCarve(sample_v_carve()),
        Operation::Inlay(sample_inlay()),
        Operation::PhotoVCarve(sample_photo_v_carve()),
    ];
    for op in kinds {
        // One of each on the top, and the same again on the bottom.
        project.operations.push(op.clone().with_face(Face::Top));
        project.operations.push(op.with_face(Face::Bottom));
    }
    let mut below = sample_tab("t-below", 4.0, 0.0);
    below.face = Face::Bottom;
    project.tabs = vec![sample_tab("t-above", 20.0, 0.0), below];
    project
}

/// Where instance `id` puts the point `p` of its definition, project
/// space.
fn place(project: &Project, id: &str, p: Point) -> Point {
    instance(project, id).transform.apply(p)
}

fn instance<'p>(project: &'p Project, id: &str) -> &'p FeatureInstance {
    project
        .instances
        .iter()
        .find(|instance| instance.id.as_str() == id)
        .unwrap_or_else(|| panic!("no instance {id}"))
}

fn ids(project: &Project) -> Vec<String> {
    project
        .operations
        .iter()
        .map(|op| format!("{} {}", op.id(), op.face().as_str()))
        .collect()
}

/// `back`, a project turned twice, is `original`: the numbers that go
/// through `W − (W − x)` within `eps_mm`, the linear part of every
/// transform and everything else exactly.
fn assert_same_within(back: &Project, original: &Project, eps_mm: f64) {
    let mut settled = back.clone();
    assert_eq!(settled.instances.len(), original.instances.len());
    for (b, o) in settled.instances.iter_mut().zip(&original.instances) {
        let (got, was) = (b.transform.coeffs(), o.transform.coeffs());
        for k in 0..4 {
            // −(−a) is a, to the bit.
            assert_approx_eq!(got[k], was[k], 0.0);
        }
        for k in 4..6 {
            assert_approx_eq!(got[k], was[k], eps_mm);
        }
        b.transform = o.transform;
        for (got, was) in [
            (&mut b.z_top_mm, o.z_top_mm),
            (&mut b.z_bottom_mm, o.z_bottom_mm),
        ] {
            assert_eq!(got.is_some(), was.is_some(), "{}", o.id);
            if let (Some(g), Some(w)) = (*got, was) {
                assert_approx_eq!(g, w, eps_mm);
            }
            *got = was;
        }
    }
    assert_eq!(settled.bitmaps.len(), original.bitmaps.len());
    for (b, o) in settled.bitmaps.iter_mut().zip(&original.bitmaps) {
        assert_approx_eq!(b.x_mm, o.x_mm, eps_mm);
        assert_approx_eq!(b.y_mm, o.y_mm, eps_mm);
        (b.x_mm, b.y_mm) = (o.x_mm, o.y_mm);
    }
    assert_eq!(settled.operations.len(), original.operations.len());
    for (b, o) in settled.operations.iter_mut().zip(&original.operations) {
        match (b, o) {
            (Operation::Profile(b), Operation::Profile(o)) => {
                if let (StartAt::Near { x_mm, y_mm }, StartAt::Near { x_mm: ox, y_mm: oy }) =
                    (b.start, o.start)
                {
                    assert_approx_eq!(x_mm, ox, eps_mm);
                    assert_approx_eq!(y_mm, oy, eps_mm);
                    b.start = o.start;
                }
            }
            (Operation::Engrave(b), Operation::Engrave(o)) => {
                for (got, was) in [(&mut b.enter, o.enter), (&mut b.leave, o.leave)] {
                    if let (
                        PathPoint::Near { x_mm, y_mm },
                        PathPoint::Near { x_mm: ox, y_mm: oy },
                    ) = (*got, was)
                    {
                        assert_approx_eq!(x_mm, ox, eps_mm);
                        assert_approx_eq!(y_mm, oy, eps_mm);
                        *got = was;
                    }
                }
            }
            _ => {}
        }
    }
    assert_eq!(&settled, original);
}

/// S30, the design's table: each flip on a marked point, with the
/// numbers worked out by hand for a 100 × 60 × 18 mm stock. The point
/// (10, 20) on the top face goes to the bed at its mirror image about
/// the flip line; a point of the flip line stays where it is in plan;
/// the top face becomes the bed and the bed the top; the plan transform
/// and the map of space say the same as the formulas, the first a mirror
/// (determinant −1) and the second a rotation (determinant +1).
#[test]
fn each_flip_is_its_table() {
    for (flip, mirrored, on_the_line) in [
        (Flip::LeftToRight, (90.0, 20.0), Point::new(50.0, 7.0)),
        (Flip::FrontToBack, (10.0, 40.0), Point::new(83.0, 30.0)),
    ] {
        let turn = Turn::of(&stock_100_60_18(flip)).unwrap();
        assert_eq!(turn.flip(), flip);
        let marked = Point3::new(10.0, 20.0, 18.0);
        assert_eq!(
            turn.point3(marked),
            Point3::new(mirrored.0, mirrored.1, 0.0),
            "{flip:?}"
        );
        assert_eq!(
            turn.point(Point::new(10.0, 20.0)),
            Point::new(mirrored.0, mirrored.1),
            "{flip:?}"
        );
        assert_eq!(turn.point(on_the_line), on_the_line, "{flip:?}");
        assert_approx_eq!(turn.z_mm(18.0), 0.0, 0.0);
        assert_approx_eq!(turn.z_mm(0.0), 18.0, 0.0);
        assert_approx_eq!(turn.z_mm(5.0), 13.0, 0.0);
        // Half the thickness on the flip line is the axis: it does not
        // move at all.
        let axis = Point3::new(on_the_line.x, on_the_line.y, 9.0);
        assert_eq!(turn.point3(axis), axis, "{flip:?}");

        // The transform and the map of space are the formulas, to the
        // bit, on points with no special place.
        for p in [
            Point3::new(10.0, 20.0, 18.0),
            Point3::new(-3.7, 61.25, 4.4),
            Point3::new(99.9, 0.1, -2.0),
        ] {
            assert_eq!(
                turn.plan().apply(Point::new(p.x, p.y)),
                turn.point(Point::new(p.x, p.y))
            );
            assert_eq!(turn.affine3().apply(p), turn.point3(p), "{flip:?} {p:?}");
        }
        let [a, b, c, d, _, _] = turn.plan().coeffs();
        assert_approx_eq!(a * d - b * c, -1.0, 0.0);
        assert_approx_eq!(turn.affine3().determinant(), 1.0, 0.0);
        assert!(!turn.affine3().mirrors());
    }
    // Left to right is the mirror `dc-geometry` already has, about the
    // stock's centre line.
    let left_to_right = Turn::of(&stock_100_60_18(Flip::LeftToRight)).unwrap();
    assert_eq!(left_to_right.plan(), Transform::mirror_x_about(50.0));
    // The two flips differ by a half turn of the stock in plan about its
    // centre: (x, y) to (100 − x, 60 − y).
    let front_to_back = Turn::of(&stock_100_60_18(Flip::FrontToBack)).unwrap();
    assert_eq!(
        front_to_back.point(left_to_right.point(Point::new(10.0, 20.0))),
        Point::new(90.0, 40.0)
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The turn is its own inverse for any point and any stock, within
    /// [`TWICE_MM`], and the points of the flip line are fixed in plan
    /// exactly: `W − W/2` is `W/2` to the bit.
    #[test]
    fn the_turn_is_its_own_inverse(
        left_to_right in any::<bool>(),
        width_mm in 1.0..6000.0_f64,
        height_mm in 1.0..6000.0_f64,
        thickness_mm in 0.5..300.0_f64,
        x in -6000.0..6000.0_f64,
        y in -6000.0..6000.0_f64,
        z in -300.0..600.0_f64,
    ) {
        let mut project = two_sided_project();
        project.stock.width_mm = width_mm;
        project.stock.height_mm = height_mm;
        project.stock.thickness_mm = Some(thickness_mm);
        let flip = if left_to_right { Flip::LeftToRight } else { Flip::FrontToBack };
        project.stock.sides = Sides::Two { flip };
        let turn = Turn::of(&project).unwrap();
        let p = Point3::new(x, y, z);
        let back = turn.point3(turn.point3(p));
        prop_assert!((back.x - p.x).abs() <= TWICE_MM, "{back:?}");
        prop_assert!((back.y - p.y).abs() <= TWICE_MM, "{back:?}");
        prop_assert!((back.z - p.z).abs() <= TWICE_MM, "{back:?}");
        let on_line = match flip {
            Flip::LeftToRight => Point::new(width_mm / 2.0, y),
            Flip::FrontToBack => Point::new(x, height_mm / 2.0),
        };
        prop_assert_eq!(turn.point(on_line), on_line);
        // The mirror image is as far past the line as the point was
        // before it.
        let image = turn.point(Point::new(x, y));
        match flip {
            Flip::LeftToRight => {
                prop_assert!(((image.x - width_mm / 2.0) + (x - width_mm / 2.0)).abs() <= TWICE_MM);
                prop_assert_eq!(image.y.to_bits(), y.to_bits());
            }
            Flip::FrontToBack => {
                prop_assert!(((image.y - height_mm / 2.0) + (y - height_mm / 2.0)).abs() <= TWICE_MM);
                prop_assert_eq!(image.x.to_bits(), x.to_bits());
            }
        }
    }

    /// Turning the turned project gives the project again, whatever its
    /// stock and wherever its instances are (moved, turned, scaled, and
    /// already mirrored): exactly, but for the numbers that go through
    /// `W − (W − x)`, which are within [`TWICE_MM`]
    /// ([`assert_same_within`]).
    #[test]
    fn turning_twice_is_the_project_again(
        left_to_right in any::<bool>(),
        width_mm in 10.0..3000.0_f64,
        height_mm in 10.0..3000.0_f64,
        thickness_mm in 1.0..200.0_f64,
        placed in proptest::collection::vec(
            (-3000.0..3000.0_f64, -3000.0..3000.0_f64, 0.0..(2.0 * PI), 0.05..20.0_f64, any::<bool>()),
            5,
        ),
        heights in proptest::collection::vec(
            (proptest::option::of(0.0..200.0_f64), proptest::option::of(0.0..200.0_f64)),
            5,
        ),
        bitmap_at in (-500.0..3000.0_f64, -500.0..3000.0_f64, 1.0..400.0_f64),
        near in (-100.0..3000.0_f64, -100.0..3000.0_f64),
    ) {
        let flip = if left_to_right { Flip::LeftToRight } else { Flip::FrontToBack };
        let mut project = everything(flip);
        project.stock.width_mm = width_mm;
        project.stock.height_mm = height_mm;
        project.stock.thickness_mm = Some(thickness_mm);
        for (instance, ((dx, dy, angle, scale, mirrored), (top, bottom))) in
            project.instances.iter_mut().zip(placed.into_iter().zip(heights))
        {
            let size = if mirrored { Transform::scale(-scale, scale) } else { Transform::scale(scale, scale) };
            instance.transform = size.then(Transform::rotate(angle)).then(Transform::translate(dx, dy));
            instance.z_top_mm = top;
            instance.z_bottom_mm = bottom;
        }
        project.bitmaps = vec![gradient_bitmap(bitmap_at.0, bitmap_at.1, bitmap_at.2)];
        for op in &mut project.operations {
            if let Operation::Profile(profile) = op {
                profile.start = StartAt::Near { x_mm: near.0, y_mm: near.1 };
            }
        }
        let turned = project.turned().unwrap();
        prop_assert_ne!(&turned, &project);
        assert_same_within(&turned.turned().unwrap(), &project, TWICE_MM);
    }
}

/// Where every number is whole, turning twice is the project to the last
/// bit: the fixture, and the project with everything in it, both flips.
/// The middle of the thickness (the band rule of 2026-12-07): half the
/// thickness, worked out here, for both flips and thicknesses that are
/// and are not whole numbers; and the turn leaves it exactly where it is,
/// so it is one plane of the stock seen from either face.
#[test]
fn the_middle_of_the_thickness_is_where_the_turn_leaves_it() {
    for flip in FLIPS {
        for (thickness_mm, middle_mm) in [
            (18.0, 9.0),
            (25.0, 12.5),
            (25.3, 12.65),
            (0.1, 0.05),
            (6000.7, 3000.35),
        ] {
            let mut project = stock_100_60_18(flip);
            project.stock.thickness_mm = Some(thickness_mm);
            let turn = Turn::of(&project).unwrap();
            let mid_mm = turn.mid_z_mm();
            assert_approx_eq!(mid_mm, middle_mm, 1e-12);
            assert_eq!(
                turn.z_mm(mid_mm).to_bits(),
                mid_mm.to_bits(),
                "{flip:?}, {thickness_mm}"
            );
            // Seen from the other face the middle is the same height.
            let view = project.on_side(Face::Bottom).unwrap();
            assert_eq!(
                Turn::of(&view).unwrap().mid_z_mm().to_bits(),
                mid_mm.to_bits()
            );
        }
    }
}

#[test]
fn turning_a_project_of_whole_numbers_twice_is_exact() {
    for flip in FLIPS {
        let project = everything(flip);
        let turned = project.turned().unwrap();
        assert_ne!(turned, project, "{flip:?}");
        assert_eq!(turned.turned().unwrap(), project, "{flip:?}");
    }
    let fixture = two_sided_project();
    assert_eq!(fixture.turned().unwrap().turned().unwrap(), fixture);
}

/// What `turned` maps, each against a number worked out by hand, on the
/// 100 × 60 × 18 mm stock; and what it leaves alone.
#[test]
fn the_turned_project_is_the_stock_turned_over() {
    for flip in FLIPS {
        let project = everything(flip);
        let turned = project.turned().unwrap();
        let mirror = |x: f64, y: f64| match flip {
            Flip::LeftToRight => Point::new(100.0 - x, y),
            Flip::FrontToBack => Point::new(x, 60.0 - y),
        };

        // Left alone: the stock, work zero, the heights, the tools, the
        // definitions, the groups and both lists of tabs but for a
        // Profile tab's face.
        assert_eq!(turned.stock, project.stock, "{flip:?}");
        assert_eq!(turned.origin, project.origin);
        assert_eq!(turned.heights, project.heights);
        assert_eq!(turned.tools, project.tools);
        assert_eq!(turned.definitions, project.definitions);
        assert_eq!(turned.groups, project.groups);
        assert_eq!(turned.model_tabs, project.model_tabs);
        assert_eq!(turned.post_processor, project.post_processor);

        // The alignment hole `i2` is at (8, 8); the ball `i1` at (30,
        // 30), from 3 to 23 mm of 26 in the fixture, here of 18: from
        // 18 − 23 = −5 to 18 − 3 = 15.
        assert_eq!(place(&turned, "i2", Point::new(0.0, 0.0)), mirror(8.0, 8.0));
        assert_eq!(
            place(&turned, "i1", Point::new(0.0, 0.0)),
            mirror(30.0, 30.0)
        );
        let ball = instance(&turned, "i1");
        assert_eq!((ball.z_top_mm, ball.z_bottom_mm), (Some(15.0), Some(-5.0)));
        // A hole has no heights, and still has none.
        let hole = instance(&turned, "i2");
        assert_eq!((hole.z_top_mm, hole.z_bottom_mm), (None, None));

        // The model is seen from below.
        assert!(turned.models.iter().all(|m| m.seen_from == Face::Bottom));

        // The bitmap's footprint, 30 × 15 mm from (12, 7), is the
        // mirrored rectangle: from (58, 7) left to right, from (12, 38)
        // front to back; its size and pixels are as they were.
        let (was, now) = (&project.bitmaps[0], &turned.bitmaps[0]);
        let corner = match flip {
            Flip::LeftToRight => (58.0, 7.0),
            Flip::FrontToBack => (12.0, 38.0),
        };
        assert_eq!((now.x_mm, now.y_mm), corner, "{flip:?}");
        assert_eq!(
            (now.width_mm, now.height_mm, &now.png_base64),
            (was.width_mm, was.height_mm, &was.png_base64)
        );

        // Points inside operations name the same place of the stock.
        let mut seen = 0;
        for (was, now) in project.operations.iter().zip(&turned.operations) {
            assert_eq!(now.face(), was.face().other(), "{}", was.id());
            assert_eq!(now.id(), was.id());
            match now {
                Operation::Profile(profile) if profile.id.as_str() == "p1" => {
                    let at = mirror(11.0, 23.0);
                    assert_eq!(
                        profile.start,
                        StartAt::Near {
                            x_mm: at.x,
                            y_mm: at.y
                        }
                    );
                    seen += 1;
                }
                Operation::Engrave(engrave) => {
                    let (enter, leave) = (mirror(70.0, 5.0), mirror(3.0, 41.0));
                    assert_eq!(
                        engrave.enter,
                        PathPoint::Near {
                            x_mm: enter.x,
                            y_mm: enter.y
                        }
                    );
                    assert_eq!(
                        engrave.leave,
                        PathPoint::Near {
                            x_mm: leave.x,
                            y_mm: leave.y
                        }
                    );
                    seen += 1;
                }
                // Every other kind is the operation it was, on the
                // other face: its angle, its depth, its targets.
                _ => assert_eq!(&now.clone().with_face(was.face()), was),
            }
        }
        assert_eq!(seen, 4, "a Profile and an Engrave a side");

        // A Profile tab changes face and nothing else.
        for (was, now) in project.tabs.iter().zip(&turned.tabs) {
            assert_eq!(now.face, was.face.other());
            let mut same = now.clone();
            same.face = was.face;
            assert_eq!(&same, was);
        }
    }
}

/// Acceptance 196's geometry, capability 157: work zero is the same
/// point of the table on both sides, for every zero the project offers
/// and both flips, and a marked point of the top is written by the
/// bottom's programs at its mirror image. A program writes a point `p`
/// of its view as `p − o`, `o` the view's `origin.xy.point_mm(&stock)`.
///
/// The marked point is (10, 20) on a 100 × 60 mm stock. Left to right it
/// lies at (90, 20) of the table once turned, front to back at (10, 40).
/// Each row is a zero, where it is on the table, and what the top, the
/// left-to-right bottom and the front-to-back bottom write.
#[test]
fn work_zero_is_not_turned() {
    type Written = (f64, f64);
    type Row = (OriginXy, Written, Written, Written, Written);
    let rows: [Row; 6] = [
        (
            OriginXy::BottomLeft,
            (0.0, 0.0),
            (10.0, 20.0),
            (90.0, 20.0),
            (10.0, 40.0),
        ),
        (
            OriginXy::BottomRight,
            (100.0, 0.0),
            (-90.0, 20.0),
            (-10.0, 20.0),
            (-90.0, 40.0),
        ),
        (
            OriginXy::TopLeft,
            (0.0, 60.0),
            (10.0, -40.0),
            (90.0, -40.0),
            (10.0, -20.0),
        ),
        (
            OriginXy::TopRight,
            (100.0, 60.0),
            (-90.0, -40.0),
            (-10.0, -40.0),
            (-90.0, -20.0),
        ),
        // The centre is on both flip lines: the bottom's numbers are the
        // top's with X negated (left to right) or Y negated.
        (
            OriginXy::Centre,
            (50.0, 30.0),
            (-40.0, -10.0),
            (40.0, -10.0),
            (-40.0, 10.0),
        ),
        // A custom zero is a point of the table, and is not mirrored.
        (
            OriginXy::Custom {
                x_mm: 25.0,
                y_mm: 5.0,
            },
            (25.0, 5.0),
            (-15.0, 15.0),
            (65.0, 15.0),
            (-15.0, 35.0),
        ),
    ];
    for (xy, table, top, left_to_right, front_to_back) in rows {
        for (flip, bottom) in [
            (Flip::LeftToRight, left_to_right),
            (Flip::FrontToBack, front_to_back),
        ] {
            for z in [OriginZ::StockTop, OriginZ::StockBottom] {
                let mut project = stock_100_60_18(flip);
                project.origin = MachineOrigin { xy: xy.clone(), z };
                // The marked point is the centre of a hole placed there.
                project.instances[1].transform = Transform::translate(10.0, 20.0);
                let written = |view: &Project| {
                    let zero = view.origin.xy.point_mm(&view.stock);
                    assert_eq!((zero.x, zero.y), table, "{xy:?} {flip:?}");
                    let at = place(view, "i2", Point::new(0.0, 0.0));
                    (at.x - zero.x, at.y - zero.y)
                };
                let above = project.on_side(Face::Top).unwrap();
                let below = project.on_side(Face::Bottom).unwrap();
                assert_eq!(written(&above), top, "{xy:?} {flip:?}");
                assert_eq!(written(&below), bottom, "{xy:?} {flip:?}");
                // Nothing of the setup changes: the same stock on the
                // same rectangle of the table, the same zero, and Z zero
                // by the project's choice on the face that is up.
                assert_eq!(below.origin, project.origin);
                assert_eq!(below.stock, project.stock);
                assert_eq!(below.heights, project.heights);
            }
        }
    }
}

/// A view holds the operations and the Profile tabs of its face and no
/// others, each on the view's top, in the project's order; a model's
/// tabs are in both. The top view is the project itself but for what it
/// leaves out, and the bottom view is the turned project.
#[test]
fn a_view_holds_only_its_sides_operations_and_tabs() {
    for flip in FLIPS {
        let project = everything(flip);
        let above = project.on_side(Face::Top).unwrap();
        let below = project.on_side(Face::Bottom).unwrap();

        let expected = |face: Face| -> Vec<String> {
            project
                .operations
                .iter()
                .filter(|op| op.face() == face)
                .map(|op| format!("{} top", op.id()))
                .collect()
        };
        assert_eq!(ids(&above), expected(Face::Top));
        assert_eq!(ids(&below), expected(Face::Bottom));
        assert_eq!(above.operations.len(), 11, "o1 to o3 and one of each kind");
        assert_eq!(below.operations.len(), 10, "o4, o5 and one of each kind");

        let tabs = |view: &Project| -> Vec<String> {
            view.tabs
                .iter()
                .map(|tab| format!("{} {}", tab.id, tab.face.as_str()))
                .collect()
        };
        assert_eq!(tabs(&above), vec!["t-above top"]);
        assert_eq!(tabs(&below), vec!["t-below top"]);
        assert_eq!(above.model_tabs, project.model_tabs);
        assert_eq!(below.model_tabs, project.model_tabs);

        // The top view is the project with the bottom's work taken out.
        let mut top_only = project.clone();
        top_only.operations.retain(|op| op.face() == Face::Top);
        top_only.tabs.retain(|tab| tab.face == Face::Top);
        assert_eq!(above, top_only);

        // The bottom view is the turned project with what is then on
        // its bottom taken out.
        let mut turned = project.turned().unwrap();
        turned.operations.retain(|op| op.face() == Face::Top);
        turned.tabs.retain(|tab| tab.face == Face::Top);
        assert_eq!(below, turned);
        assert!(below.stock.sides.is_two(), "the view keeps its sides");
    }
}

/// A project with one side has no bottom view, by a typed error, and is
/// its own top view to the last field; so has a two-sided one whose
/// thickness is unset, or whose stock has no size.
#[test]
fn a_one_sided_project_has_no_bottom_view() {
    for (name, project) in [
        ("sample", sample_project()),
        ("drawing", drawing_project()),
        ("photo", photo_project()),
        ("relief", relief_project()),
    ] {
        assert_eq!(project.stock.sides, Sides::One, "{name}");
        assert_eq!(Turn::of(&project), Err(SideError::OneSided), "{name}");
        assert_eq!(project.turned(), Err(SideError::OneSided), "{name}");
        assert_eq!(
            project.on_side(Face::Bottom),
            Err(SideError::OneSided),
            "{name}"
        );
        assert_eq!(project.on_side(Face::Top).as_ref(), Ok(&project), "{name}");
    }

    let mut unmeasured = two_sided_project();
    unmeasured.stock.thickness_mm = None;
    assert_eq!(unmeasured.turned(), Err(SideError::NoThickness));
    assert_eq!(
        unmeasured.on_side(Face::Bottom),
        Err(SideError::NoThickness)
    );
    assert!(unmeasured.on_side(Face::Top).is_ok());

    for (width_mm, height_mm, thickness_mm) in [
        (0.0, 60.0, 26.0),
        (60.0, -1.0, 26.0),
        (60.0, 60.0, 0.0),
        (f64::NAN, 60.0, 26.0),
        (60.0, f64::INFINITY, 26.0),
        (60.0, 60.0, f64::NAN),
    ] {
        let mut project = two_sided_project();
        project.stock.width_mm = width_mm;
        project.stock.height_mm = height_mm;
        project.stock.thickness_mm = Some(thickness_mm);
        assert_eq!(
            project.on_side(Face::Bottom),
            Err(SideError::StockSize),
            "{width_mm} × {height_mm} × {thickness_mm}"
        );
    }
    // Each says what to do about it.
    assert!(SideError::OneSided.to_string().contains("one side"));
    assert!(SideError::NoThickness.to_string().contains("thickness"));
}

/// One-sided invariance over every project file the repository commits:
/// each that loads with one side is its own top view, field for field,
/// and has no bottom view. The two-sided fixture and the spoon quick
/// start's project are the two with both.
#[test]
fn every_committed_one_sided_project_is_its_own_top_view() {
    let mut files = Vec::new();
    dcv_files(&repo_root(), &mut files);
    let (mut one_sided, mut two_sided) = (0, 0);
    for path in &files {
        let Ok(loaded) = load(&std::fs::read(path).unwrap()) else {
            continue;
        };
        let project = loaded.project;
        if project.stock.sides.is_two() {
            two_sided += 1;
            let above = project.on_side(Face::Top).unwrap();
            let below = project.on_side(Face::Bottom).unwrap();
            if path.ends_with("book/spoon.dcv") {
                // The spoon quick start's project: the Drill, a rough
                // and a finish on the top, a rough and a finish below.
                assert_eq!(ids(&above), vec!["op1 top", "op2 top", "op3 top"]);
                assert_eq!(ids(&below), vec!["op4 top", "op5 top"]);
            } else {
                assert_eq!(ids(&above), vec!["o1 top", "o2 top", "o3 top"]);
                assert_eq!(ids(&below), vec!["o4 top", "o5 top"]);
            }
            continue;
        }
        one_sided += 1;
        assert_eq!(
            project.on_side(Face::Top).as_ref(),
            Ok(&project),
            "{}",
            path.display()
        );
        assert_eq!(
            project.on_side(Face::Bottom),
            Err(SideError::OneSided),
            "{}",
            path.display()
        );
    }
    assert!(one_sided > 150, "only {one_sided} one-sided files load");
    assert_eq!(
        two_sided, 3,
        "the fixture two-sided.dcv at format 33 and 34, and the spoon quick start's spoon.dcv"
    );
}

/// The geometry behind acceptance 197: a circle's centre found in the
/// top view and in the bottom view, the second turned back, is one point
/// within 10⁻⁹ mm, for both flips, wherever the circle's instance is and
/// however it is turned, scaled or already mirrored. So a hole cut from
/// both sides is on one axis.
#[test]
fn a_hole_seen_from_both_sides_is_on_one_axis() {
    let placings = [
        Transform::translate(8.0, 8.0),
        Transform::rotate(0.7).then(Transform::translate(71.3, 44.9)),
        Transform::scale(-1.5, 1.5)
            .then(Transform::rotate(-2.1))
            .then(Transform::translate(33.3, 12.1)),
    ];
    for flip in FLIPS {
        for placing in placings {
            let mut project = stock_100_60_18(flip);
            project.instances[1].transform = placing;
            let turn = Turn::of(&project).unwrap();
            let centre = |view: &Project| {
                let hole = instance(view, "i2");
                let outline = &view.definitions[&hole.definition].profiles[0];
                let placed = Contour::new(hole.transform.apply_polyline(outline).unwrap()).unwrap();
                assert!(placed.is_ccw(), "an outer is counter-clockwise in a view");
                as_circle(placed.polyline(), 1e-9).expect("still a circle")
            };
            let (above, radius_above) = centre(&project.on_side(Face::Top).unwrap());
            let (below, radius_below) = centre(&project.on_side(Face::Bottom).unwrap());
            let back = turn.point(below);
            assert_approx_eq!(back.x, above.x, 1e-9);
            assert_approx_eq!(back.y, above.y, 1e-9);
            assert_approx_eq!(radius_below, radius_above, 1e-9);
            // And it is where the instance puts it.
            let expected = placing.apply(Point::new(0.0, 0.0));
            assert_approx_eq!(above.x, expected.x, 1e-9);
            assert_approx_eq!(above.y, expected.y, 1e-9);
        }
    }
}

/// Tabs are carried to their mirrored places by their instance: a
/// Profile tab's and a model tab's point, placed in the bottom view, is
/// the turn of where the project has it, and nothing of the tab itself
/// changes.
#[test]
fn tabs_follow_their_instance() {
    for flip in FLIPS {
        let project = everything(flip);
        let turn = Turn::of(&project).unwrap();
        let below = project.on_side(Face::Bottom).unwrap();
        let tab = &below.tabs[0];
        assert_eq!(
            (tab.x_mm, tab.y_mm, tab.height_mm),
            (4.0, 0.0, 2.0),
            "the point and the height are the tab's own"
        );
        assert_eq!(
            place(
                &below,
                tab.instance.as_str(),
                Point::new(tab.x_mm, tab.y_mm)
            ),
            turn.point(place(
                &project,
                tab.instance.as_str(),
                Point::new(tab.x_mm, tab.y_mm)
            ))
        );
        for tab in &below.model_tabs {
            let at = Point::new(tab.x_mm, tab.y_mm);
            let was = place(&project, tab.instance.as_str(), at);
            assert_eq!(place(&below, tab.instance.as_str(), at), turn.point(was));
        }
        // The ball's tab at (5, 5) of its definition is at (35, 35) of
        // the top: (65, 35) of the bottom left to right, (35, 25) front
        // to back.
        let first = &below.model_tabs[0];
        let expected = match flip {
            Flip::LeftToRight => Point::new(65.0, 35.0),
            Flip::FrontToBack => Point::new(35.0, 25.0),
        };
        assert_eq!(
            place(&below, "i1", Point::new(first.x_mm, first.y_mm)),
            expected
        );
    }
}

/// The handedness the module's documentation states, from first
/// principles, for both flips (S30: "re-derived for the mirrored view
/// and tested, not assumed"):
///
/// - a counter-clockwise outline with arcs is placed in the bottom view
///   with its vertices in the drawn order and every bulge negated, so it
///   runs clockwise there, and `Contour::new` makes it counter-clockwise
///   again with the area it had;
/// - an open path keeps its first vertex first, and what is on its left
///   in the view is on its right in project space;
/// - a line at 30° in the view lies at 150° in project space.
#[test]
fn the_mirror_reverses_every_sense_seen_from_project_space() {
    // A 20 × 6 mm slot with half-round ends, counter-clockwise, and an
    // open path with a corner.
    let slot = Polyline::new(
        vec![
            Vertex::new(10.0, 0.0, 0.0),
            Vertex::new(30.0, 0.0, 1.0),
            Vertex::new(30.0, 6.0, 0.0),
            Vertex::new(10.0, 6.0, 1.0),
        ],
        true,
    );
    assert!(slot.signed_area_mm2() > 0.0);
    let path = Polyline::new(
        vec![
            Vertex::new(5.0, 5.0, 0.0),
            Vertex::new(25.0, 5.0, 0.0),
            Vertex::new(25.0, 15.0, 0.0),
        ],
        false,
    );
    for flip in FLIPS {
        let mut project = stock_100_60_18(flip);
        let turn = Turn::of(&project).unwrap();
        let drawn = project.instances[1].definition.clone();
        project.definitions.get_mut(&drawn).unwrap().profiles = vec![slot.clone(), path.clone()];
        project.instances[1].transform =
            Transform::rotate(0.4).then(Transform::translate(40.0, 20.0));
        let below = project.on_side(Face::Bottom).unwrap();
        let placed = |view: &Project, k: usize| {
            let it = instance(view, "i2");
            it.transform
                .apply_polyline(&view.definitions[&it.definition].profiles[k])
                .unwrap()
        };

        // The outline.
        let (above_slot, below_slot) = (placed(&project, 0), placed(&below, 0));
        assert!(above_slot.signed_area_mm2() > 0.0);
        assert_approx_eq!(
            below_slot.signed_area_mm2(),
            -above_slot.signed_area_mm2(),
            1e-9
        );
        for (a, b) in above_slot.vertices().iter().zip(below_slot.vertices()) {
            let image = turn.point(a.point());
            assert_approx_eq!(b.x, image.x, 1e-9);
            assert_approx_eq!(b.y, image.y, 1e-9);
            assert_approx_eq!(b.bulge, -a.bulge, 0.0);
        }
        let outer = Contour::new(below_slot.clone()).unwrap();
        assert!(outer.is_ccw());
        assert_approx_eq!(outer.signed_area_mm2(), above_slot.signed_area_mm2(), 1e-9);
        // `Turn::polyline` is the same map.
        assert_eq!(turn.polyline(&above_slot).unwrap().vertices().len(), 4);
        for (a, b) in turn
            .polyline(&above_slot)
            .unwrap()
            .vertices()
            .iter()
            .zip(below_slot.vertices())
        {
            assert_approx_eq!(a.x, b.x, 1e-9);
            assert_approx_eq!(a.y, b.y, 1e-9);
            assert_approx_eq!(a.bulge, b.bulge, 0.0);
        }

        // The open path: first vertex first, and left is right.
        let (above_path, below_path) = (placed(&project, 1), placed(&below, 1));
        let first = turn.point(above_path.vertices()[0].point());
        assert_approx_eq!(below_path.vertices()[0].x, first.x, 1e-9);
        assert_approx_eq!(below_path.vertices()[0].y, first.y, 1e-9);
        let along = |p: &Polyline| {
            let (a, b) = (p.vertices()[0], p.vertices()[1]);
            (b.x - a.x, b.y - a.y)
        };
        // The left normal of a direction (dx, dy) is (−dy, dx)
        // (`Side::Left`).
        let left = |(dx, dy): (f64, f64)| (-dy, dx);
        let (seen_above, seen_below) = (left(along(&above_path)), left(along(&below_path)));
        // The view's left, as a direction of project space: the mirror's
        // linear part, which is its own inverse.
        let origin = turn.point(Point::new(0.0, 0.0));
        let tip = turn.point(Point::new(seen_below.0, seen_below.1));
        let in_project = (tip.x - origin.x, tip.y - origin.y);
        assert_approx_eq!(in_project.0, -seen_above.0, 1e-9);
        assert_approx_eq!(in_project.1, -seen_above.1, 1e-9);

        // A raster at 30° in the view, in project space.
        let (sin, cos) = (30.0_f64).to_radians().sin_cos();
        let tip = turn.point(Point::new(cos, sin));
        let angle_deg = (tip.y - origin.y)
            .atan2(tip.x - origin.x)
            .to_degrees()
            .rem_euclid(180.0);
        assert_approx_eq!(angle_deg, 150.0, 1e-9);
    }
}

/// An irregular four-cornered solid, wound outward: no symmetry that
/// could hide a mirror. Its base is the triangle (0, 0), (4, 0), (0, 3)
/// on Z 0 and its apex is at (1, 1, 5); its volume is 6 · 5 / 3 = 10.
fn spike_model() -> Model {
    let positions = [
        [0.0_f32, 0.0, 0.0],
        [4.0, 0.0, 0.0],
        [0.0, 3.0, 0.0],
        [1.0, 1.0, 5.0],
    ];
    let triangles = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]];
    Model {
        id: ModelId::new("m1"),
        name: "Spike".into(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(&positions, &triangles)),
        }),
        seen_from: Face::Top,
    }
}

/// The spike on the 100 × 60 × 18 mm stock, turned 0.3 rad and moved to
/// (20, 15), from 2 to 12 mm: twice its own height.
fn spike_project(flip: Flip, transform: Transform) -> Project {
    let mut project = stock_100_60_18(flip);
    let definition = FeatureDefinition {
        id: DefinitionId::new("d1"),
        name: "Spike".into(),
        shape: None,
        profiles: vec![Polyline::new(
            vec![
                Vertex::new(0.0, 0.0, 0.0),
                Vertex::new(4.0, 0.0, 0.0),
                Vertex::new(0.0, 3.0, 0.0),
            ],
            true,
        )],
        model: Some(ModelId::new("m1")),
    };
    project.models = vec![spike_model()];
    project.instances.truncate(1);
    project.instances[0].transform = transform;
    project.instances[0].z_top_mm = Some(12.0);
    project.instances[0].z_bottom_mm = Some(2.0);
    project.definitions = BTreeMap::from([(definition.id.clone(), definition)]);
    project.model_tabs.clear();
    project
}

/// The mesh of instance `id` where the project puts it: the model's own
/// mesh, its height fitted between the instance's bottom and top, placed
/// by the instance's transform. What `dc_job::model::world_mesh` does,
/// written out here; `dc-job`'s `tests/sides.rs` holds the real one to
/// the same facts on the generated shapes.
fn world_mesh(project: &Project, id: &str) -> TriMesh {
    let placed = instance(project, id);
    let model = project.definitions[&placed.definition]
        .model
        .as_ref()
        .unwrap();
    let model = project.models.iter().find(|m| &m.id == model).unwrap();
    let local = model.local_mesh().unwrap().unwrap();
    let (top, bottom) = (placed.z_top_mm.unwrap(), placed.z_bottom_mm.unwrap());
    let fit = (top - bottom) / local.bounds().height_mm();
    local
        .map(
            &Affine3::scale(1.0, 1.0, fit)
                .then(Affine3::translate(0.0, 0.0, bottom))
                .then(Affine3::from_plan(placed.transform)),
        )
        .unwrap()
}

/// Six times the volume a mesh encloses, positive when it is wound
/// counter-clockwise seen from outside: the sum over its triangles of
/// `a · (b × c)`.
fn six_volumes(mesh: &TriMesh) -> f64 {
    mesh.corners()
        .map(|[a, b, c]| {
            a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                + a.z * (b.x * c.y - b.y * c.x)
        })
        .sum()
}

/// True when every edge of the mesh is shared by two triangles that run
/// along it opposite ways: closed, and wound one way throughout.
fn is_closed(mesh: &TriMesh) -> bool {
    let mut edges: BTreeMap<(u32, u32), i32> = BTreeMap::new();
    for &[a, b, c] in mesh.triangles() {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            *edges.entry((from, to)).or_default() += 1;
        }
    }
    edges
        .iter()
        .all(|(&(from, to), &count)| count == 1 && edges.get(&(to, from)) == Some(&1))
}

/// S30: the model in the bottom view is the model of the top view turned
/// over by [`Turn::affine3`], corner for corner and triangle for
/// triangle: closed, wound outward (the volume it had, positive), its
/// underside up. On the spike, whose every number is worked out here:
/// the apex, at (1, 1, 5) of the model and 2 + 2·5 = 12 mm on the top
/// side, is 18 − 12 = 6 mm above the bed on the bottom side, and the
/// base, at 2 mm, is the highest thing, at 16. An instance that is
/// already mirrored is turned the same.
#[test]
fn a_turned_model_is_the_rotated_mesh() {
    let placings = [
        Transform::rotate(0.3).then(Transform::translate(20.0, 15.0)),
        Transform::scale(-1.0, 1.0)
            .then(Transform::rotate(1.9))
            .then(Transform::translate(60.0, 30.0)),
    ];
    for flip in FLIPS {
        for placing in placings {
            let project = spike_project(flip, placing);
            let turn = Turn::of(&project).unwrap();
            let below_view = project.on_side(Face::Bottom).unwrap();
            let (above, below) = (world_mesh(&project, "i1"), world_mesh(&below_view, "i1"));

            assert_eq!(below.triangles(), above.triangles(), "{flip:?}");
            for (a, b) in above.positions().iter().zip(below.positions()) {
                let image = turn.affine3().apply(*a);
                assert_approx_eq!(b.x, image.x, 1e-9);
                assert_approx_eq!(b.y, image.y, 1e-9);
                assert_approx_eq!(b.z, image.z, 1e-9);
            }
            assert!(is_closed(&above) && is_closed(&below), "{flip:?}");
            // Twice the spike's own height: 6 × 20 mm³, whichever way
            // the instance is mirrored and whichever face is up.
            assert_approx_eq!(six_volumes(&above), 120.0, 1e-9);
            assert_approx_eq!(six_volumes(&below), 120.0, 1e-9);

            // The apex and the base, by hand.
            let apex_plan = turn.point(placing.apply(Point::new(1.0, 1.0)));
            let apex = below.positions()[3];
            assert_approx_eq!(apex.x, apex_plan.x, 1e-9);
            assert_approx_eq!(apex.y, apex_plan.y, 1e-9);
            assert_approx_eq!(apex.z, 6.0, 1e-9);
            assert_approx_eq!(below.bounds().min.z, 6.0, 1e-9);
            assert_approx_eq!(below.bounds().max.z, 16.0, 1e-9);
            for base in &below.positions()[..3] {
                assert_approx_eq!(base.z, 16.0, 1e-9);
            }
            // The base, which looked down, looks up: its normal's Z,
            // (b − a) × (c − a), is above 0 in the bottom view and below
            // it in the top's.
            let looks_up = |mesh: &TriMesh| {
                let [a, b, c] = mesh.corners().next().unwrap();
                (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x) > 0.0
            };
            assert!(!looks_up(&above) && looks_up(&below), "{flip:?}");
        }
    }
}

/// The model's own mesh seen from below: `z` to `h − z` and nothing
/// else, standing on 0 and reaching `h` exactly, closed and wound
/// outward. Seen from above again it is the mesh it was, bit for bit: a
/// model is never rewritten, only read the other way up.
#[test]
fn a_model_seen_from_below_and_above_again_is_the_same_mesh() {
    let above = spike_model();
    let mut below = above.clone();
    below.seen_from = Face::Bottom;
    let (up, down) = (
        above.local_mesh().unwrap().unwrap(),
        below.local_mesh().unwrap().unwrap(),
    );
    assert_eq!(down.positions().len(), 4);
    for (a, b) in up.positions().iter().zip(down.positions()) {
        assert_eq!((b.x, b.y), (a.x, a.y));
        assert_approx_eq!(b.z, 5.0 - a.z, 0.0);
    }
    assert_approx_eq!(down.bounds().min.z, 0.0, 0.0);
    assert_approx_eq!(down.bounds().max.z, 5.0, 0.0);
    assert!(is_closed(&down));
    assert_approx_eq!(six_volumes(&up), 60.0, 1e-12);
    assert_approx_eq!(six_volumes(&down), 60.0, 1e-12);
    assert_approx_eq!(
        below.natural_height_mm().unwrap(),
        above.natural_height_mm().unwrap(),
        0.0
    );

    let mut again = below.clone();
    again.seen_from = again.seen_from.other();
    assert_eq!(again, above);
    assert_eq!(again.local_mesh().unwrap().unwrap(), up);

    // Through the project: turned twice, every model is the model it
    // was and gives the very mesh it gave.
    let project = spike_project(Flip::FrontToBack, Transform::translate(20.0, 15.0));
    let twice = project.turned().unwrap().turned().unwrap();
    assert_eq!(twice.models, project.models);
    assert_eq!(
        twice.models[0].local_mesh().unwrap(),
        project.models[0].local_mesh().unwrap()
    );
}

/// A model's key differs by the face it is seen from, so nothing kept
/// for one face is taken for the other's; a mesh's and a heightmap's
/// both. Turned twice it is the key it was.
#[test]
fn a_models_key_differs_by_face() {
    let mut project = relief_project();
    project.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    let turned = project.turned().unwrap();
    assert_eq!(project.models.len(), 2, "a mesh and a heightmap");
    for (above, below) in project.models.iter().zip(&turned.models) {
        assert_eq!(below.seen_from, Face::Bottom, "{}", above.id);
        assert_ne!(below.key(), above.key(), "{}", above.id);
    }
    let twice = turned.turned().unwrap();
    for (above, again) in project.models.iter().zip(&twice.models) {
        assert_eq!(again.key(), above.key(), "{}", above.id);
    }
}

/// A heightmap has no underside but its flat base (design, open question
/// 6): seen from below it is 1 at every pixel of the same footprint, and
/// the instance's turned heights put that plane at `T − z_bottom_mm`.
/// The relief's terrain stands from 3 to 6 mm in 6 mm stock: turned
/// over, from 0 to 3, flat at 3.
#[test]
fn a_turned_heightmap_is_flat() {
    let mut project = relief_project();
    project.stock.sides = Sides::Two {
        flip: Flip::FrontToBack,
    };
    let thickness_mm = project.stock.thickness_mm.unwrap();
    assert_approx_eq!(thickness_mm, 6.0, 0.0);
    let below = project.on_side(Face::Bottom).unwrap();
    let (above_terrain, below_terrain) = (&project.models[1], &below.models[1]);
    let from_above = above_terrain.local_heights().unwrap().unwrap();
    let from_below = below_terrain.local_heights().unwrap().unwrap();
    assert!(
        from_above.height_fractions.iter().any(|f| *f < 0.5),
        "the terrain is not flat from above"
    );
    assert_eq!(
        (from_below.width_px, from_below.height_px),
        (from_above.width_px, from_above.height_px)
    );
    assert_eq!(from_below.height_fractions, vec![1.0; 16]);
    assert_approx_eq!(from_below.width_mm, from_above.width_mm, 0.0);
    assert_approx_eq!(from_below.height_mm, from_above.height_mm, 0.0);
    assert_eq!(from_below.at(Point::new(7.3, 11.9)), Some(1.0));
    assert_eq!(from_below.at(Point::new(-1.0, 5.0)), None);
    // A mesh has no heights and a heightmap no mesh, from either face.
    assert_eq!(below_terrain.local_mesh().unwrap(), None);
    assert_eq!(below.models[0].local_heights().unwrap(), None);

    let terrain = instance(&below, "i3");
    assert_approx_eq!(terrain.z_bottom_mm.unwrap(), 0.0, 0.0);
    assert_approx_eq!(terrain.z_top_mm.unwrap(), 3.0, 0.0);

    // A heightmap that cannot be read from above cannot be read from
    // below: its settings are held the same.
    let mut broken = below_terrain.clone();
    if let ModelShape::Heightmap(heightmap) = &mut broken.shape {
        heightmap.gamma = 0.0;
    }
    assert!(broken.local_heights().is_err());
}
