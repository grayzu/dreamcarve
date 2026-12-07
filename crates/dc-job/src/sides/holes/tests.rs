// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of where alignment holes go and of the hint for a project with
//! none (`docs/specs/phase-7/two-sided-design.md`, "Test plan → Holes,
//! tabs and the error in the window (slices 33, 34)"; functional 159).
//! The fixture is `two_sided_project`: a ball whose outline is the
//! square on its corner through (30 ± 10, 30) and (30, 30 ± 10), in the
//! middle of 60 × 60 × 26 mm, with four holes of 6.35 mm at (8, 8),
//! (52, 8), (8, 52) and (52, 52) and a Drill, `o1`, through them.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests fail by panicking"
)]

use dc_geometry::{Point, Polyline, Transform, assert_approx_eq, nearest_point};
use dc_project::test_support::two_sided_project;
use dc_project::{
    DefinitionId, Face, FeatureDefinition, Flip, InstanceId, MachineOrigin, Operation, OriginXy,
    Project, SideError, Sides, Stock, Turn,
};

use super::{
    HOLE_CLEARANCE_LEAST_MM, HOLE_ROWS_APART, Holes, NO_ALIGNMENT_HOLES_CODE, alignment_hint,
    alignment_holes, has_alignment_pair,
};
use crate::build::Tier;
use crate::error::JobError;

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

/// The fixture without its own alignment holes and their Drill, on a
/// stock `width_mm` × `height_mm` turned over by `flip`; the ball stays
/// centred on (30, 30).
fn bare(width_mm: f64, height_mm: f64, flip: Flip) -> Project {
    let mut project = two_sided_project();
    project.stock = Stock {
        width_mm,
        height_mm,
        thickness_mm: Some(26.0),
        sides: Sides::Two { flip },
    };
    project.instances.truncate(1);
    project.operations.retain(|op| op.id().as_str() != "o1");
    project
}

/// The mirror, written out here for the two flips.
fn by_hand(project: &Project, p: Point) -> Point {
    match project.stock.sides.flip().unwrap() {
        Flip::LeftToRight => Point::new(project.stock.width_mm - p.x, p.y),
        Flip::FrontToBack => Point::new(p.x, project.stock.height_mm - p.y),
    }
}

/// How far `p` is from the nearest closed outline of `project` that is
/// not construction geometry, mm: 0 inside one.
fn clear_of_outlines_mm(project: &Project, p: Point) -> f64 {
    let mut least_mm = f64::INFINITY;
    for instance in project.instances.iter().filter(|i| !i.construction) {
        let definition = &project.definitions[&instance.definition];
        for profile in &definition.profiles {
            let placed = instance.transform.apply_polyline(profile).unwrap();
            let contour = dc_geometry::Contour::new(placed.clone()).unwrap();
            let gap_mm = if contour.contains_point(p) {
                0.0
            } else {
                nearest_point(&placed, p).unwrap().gap_mm
            };
            least_mm = least_mm.min(gap_mm);
        }
    }
    least_mm
}

/// What every answer must hold: each pair a hole and its mirror image,
/// so the holes map to themselves as a set under the turn within
/// 10⁻⁹ mm; each hole a diameter or more from the flip line; and each
/// the clearance inside the stock and outside every outline.
fn assert_holes(project: &Project, holes: &Holes, what: &str) {
    let turn = Turn::of(project).unwrap();
    let d_mm = holes.diameter_mm;
    let clear_mm = d_mm / 2.0 + d_mm.max(HOLE_CLEARANCE_LEAST_MM);
    let centres = holes.centres();
    assert_eq!(centres.len(), 2 * holes.pairs.len(), "{what}");
    for (a, b) in &holes.pairs {
        let image = by_hand(project, *a);
        assert_approx_eq!(b.x, image.x, 1e-9);
        assert_approx_eq!(b.y, image.y, 1e-9);
        assert!(
            a.distance_to(*b) >= 2.0 * d_mm - 1e-9,
            "{what}: {a:?} {b:?}"
        );
    }
    for hole in &centres {
        let turned = turn.point(*hole);
        let back = centres
            .iter()
            .map(|other| other.distance_to(turned))
            .fold(f64::INFINITY, f64::min);
        assert!(
            back <= 1e-9,
            "{what}: {hole:?} turns to no hole ({back} mm)"
        );
        let stock = &project.stock;
        let inside = hole
            .x
            .min(hole.y)
            .min(stock.width_mm - hole.x)
            .min(stock.height_mm - hole.y);
        assert!(
            inside >= clear_mm - 1e-9,
            "{what}: {hole:?} is {inside} mm inside the stock"
        );
        let outside = clear_of_outlines_mm(project, *hole);
        assert!(
            outside >= clear_mm - 1e-9,
            "{what}: {hole:?} is {outside} mm from an outline"
        );
    }
}

/// Functional 159: the holes are pairs mirrored across the flip line,
/// clear of the stock's edge and of every outline, for both flips, and
/// where they go does not depend on the work zero, which is not turned.
/// By hand, on the fixture with holes of 6.35 mm (clearance 9.525 mm):
/// the lattice's first free line is 10 mm in from each edge, and so is
/// its first free point, so the four holes are at (10, 10), (50, 10),
/// (10, 50) and (50, 50) either way the stock is turned.
#[test]
fn holes_are_mirror_pairs_clear_of_every_outline() {
    let origins = [
        OriginXy::BottomLeft,
        OriginXy::BottomRight,
        OriginXy::TopLeft,
        OriginXy::TopRight,
        OriginXy::Centre,
        OriginXy::Custom {
            x_mm: 7.0,
            y_mm: -3.0,
        },
    ];
    for flip in FLIPS {
        let mut first: Option<Holes> = None;
        for xy in &origins {
            let mut project = bare(60.0, 60.0, flip);
            project.origin = MachineOrigin {
                xy: xy.clone(),
                ..project.origin
            };
            let holes = alignment_holes(&project, 6.35).unwrap();
            assert_holes(&project, &holes, &format!("{flip:?}, {xy:?}"));
            let mut centres: Vec<(f64, f64)> = holes.centres().iter().map(|p| (p.x, p.y)).collect();
            centres.sort_by(|a, b| a.partial_cmp(b).unwrap());
            assert_eq!(
                centres,
                [(10.0, 10.0), (10.0, 50.0), (50.0, 10.0), (50.0, 50.0)],
                "{flip:?}, {xy:?}"
            );
            match &first {
                Some(first) => assert_eq!(*first, holes, "{flip:?}, {xy:?}"),
                None => first = Some(holes),
            }
        }
    }
    // A stock that is not square, the model off both centre lines, and a
    // width that is no whole number of millimetres: the pairs are still
    // each other's images to the bit `Turn` gives, and clear.
    for flip in FLIPS {
        for diameter_mm in [3.0, 6.0, 6.35, 8.0, 12.7] {
            let project = bare(120.3, 75.5, flip);
            let holes = alignment_holes(&project, diameter_mm).unwrap();
            let what = format!("{flip:?}, {diameter_mm} mm");
            assert_holes(&project, &holes, &what);
            // Two pairs while the stock has room for two lines four
            // diameters apart beside the ball; 12.7 mm holes, 19.05 mm
            // clear of it and of the edge, may have room for one.
            if diameter_mm < 12.0 {
                assert_eq!(holes.pairs.len(), 2, "{what}");
            }
            let turn = Turn::of(&project).unwrap();
            for (a, b) in &holes.pairs {
                assert_eq!(*b, turn.point(*a), "{what}");
            }
        }
    }
}

/// A shape in the way moves a pair, and its mirror image's place too: a
/// hole is put where it and its image are both free. A 12 mm square
/// drawn over (10, 10), where the first hole went, on the left only:
/// neither that place nor its image is used. Construction geometry is
/// not in the way.
#[test]
fn a_shape_in_the_way_moves_both_holes_of_a_pair() {
    for flip in FLIPS {
        let mut project = bare(60.0, 60.0, flip);
        let square = FeatureDefinition {
            id: DefinitionId::new("d9"),
            name: "Square".into(),
            shape: None,
            profiles: vec![Polyline::new(
                [(-6.0, -6.0), (6.0, -6.0), (6.0, 6.0), (-6.0, 6.0)]
                    .iter()
                    .map(|(x, y)| dc_geometry::Vertex::line(*x, *y))
                    .collect(),
                true,
            )],
            model: None,
        };
        let mut placed = project.instances[0].clone();
        placed.id = InstanceId::new("i9");
        placed.definition = square.id.clone();
        placed.transform = Transform::translate(10.0, 10.0);
        placed.z_top_mm = None;
        placed.z_bottom_mm = None;
        project.definitions.insert(square.id.clone(), square);
        project.instances.push(placed);

        let holes = alignment_holes(&project, 6.35).unwrap();
        assert_holes(&project, &holes, &format!("{flip:?}"));
        let centres = holes.centres();
        for taken in [
            Point::new(10.0, 10.0),
            by_hand(&project, Point::new(10.0, 10.0)),
        ] {
            assert!(
                centres.iter().all(|c| c.distance_to(taken) > 1.0),
                "{flip:?}: a hole at {taken:?}: {centres:?}"
            );
        }

        // As construction geometry the square is not in the way.
        project.instances[1].construction = true;
        let free = alignment_holes(&project, 6.35).unwrap();
        assert!(free.centres().contains(&Point::new(10.0, 10.0)), "{flip:?}");
    }
}

/// Lines of holes nearer each other than four diameters are one pair:
/// on a stock 30 mm along the flip line, holes of 6 mm (clearance 9 mm)
/// have lines from 9 to 21 mm, 12 mm apart, under 24.
#[test]
fn lines_too_near_each_other_give_one_pair() {
    for flip in FLIPS {
        let (width_mm, height_mm) = match flip {
            Flip::LeftToRight => (200.0, 30.0),
            Flip::FrontToBack => (30.0, 200.0),
        };
        let mut project = bare(width_mm, height_mm, flip);
        // The ball is not on this stock: leave the holes alone.
        project.instances.clear();
        project.operations.clear();
        project.model_tabs.clear();
        let holes = alignment_holes(&project, 6.0).unwrap();
        assert_holes(&project, &holes, &format!("{flip:?}"));
        assert_eq!(holes.pairs.len(), 1, "{flip:?}");
        let (a, b) = holes.pairs[0];
        assert!(
            a.distance_to(b) >= 200.0 - 2.0 * 9.0 - 1.0,
            "{flip:?}: {a:?} {b:?}"
        );
        const { assert!(12.0 < HOLE_ROWS_APART * 6.0) };
    }
}

/// No room is refused, with the diameter; so are a project with one
/// side, a stock that cannot be turned over, and a diameter that is no
/// length. Nothing is returned to add.
#[test]
fn no_room_is_refused() {
    for flip in FLIPS {
        // 20 mm holes want 30 mm clear of each edge of a 60 mm stock,
        // and the ball is in the middle.
        let project = bare(60.0, 60.0, flip);
        let refused = alignment_holes(&project, 20.0).unwrap_err();
        assert!(
            matches!(refused, JobError::NoRoomForAlignmentHoles { diameter_mm } if (diameter_mm - 20.0).abs() < 1e-12),
            "{refused:?}"
        );
        assert!(refused.to_string().contains("20"), "{refused}");
        // A stock the ball's outline fills: 9.525 mm clear of the edge
        // is under 9.525 mm from the outline everywhere.
        let filled = bare(40.0, 40.0, flip);
        let mut filled = filled;
        filled.instances[0].transform = Transform::translate(20.0, 20.0);
        let refused = alignment_holes(&filled, 6.35).unwrap_err();
        assert!(
            matches!(refused, JobError::NoRoomForAlignmentHoles { .. }),
            "{refused:?}"
        );

        for bad in [0.0, -6.0, f64::NAN, f64::INFINITY] {
            let refused = alignment_holes(&project, bad).unwrap_err();
            assert!(
                matches!(refused, JobError::AlignmentHoleDiameter { .. }),
                "{refused:?}"
            );
        }
        let mut no_thickness = project.clone();
        no_thickness.stock.thickness_mm = None;
        let refused = alignment_holes(&no_thickness, 6.35).unwrap_err();
        assert!(
            matches!(refused, JobError::Side(SideError::NoThickness)),
            "{refused:?}"
        );
    }
    let mut one_sided = bare(60.0, 60.0, Flip::LeftToRight);
    one_sided.stock.sides = Sides::One;
    let refused = alignment_holes(&one_sided, 6.35).unwrap_err();
    assert!(
        matches!(refused, JobError::Side(SideError::OneSided)),
        "{refused:?}"
    );
}

/// Functional 159: a two-sided project with no pair of same-sized holes
/// mirrored across the flip line, each drilled or bored from the top
/// side, gets a hint and not a warning or an error; one with a pair,
/// and a project with one side, get nothing.
#[test]
fn a_project_with_no_pair_gets_the_hint() {
    // The fixture has its four holes and their Drill.
    let fixture = two_sided_project();
    assert!(has_alignment_pair(&fixture));
    assert_eq!(alignment_hint(&fixture), None);

    // None at all.
    let none = bare(60.0, 60.0, Flip::LeftToRight);
    let hint = alignment_hint(&none).expect("a hint");
    assert_eq!(hint.code.as_deref(), Some(NO_ALIGNMENT_HOLES_CODE));
    assert_eq!(hint.tier, Tier::Hint);
    assert_eq!(hint.field.as_deref(), Some("stock.sides"));
    assert_eq!(hint.op, None);
    assert!(hint.message.contains("left to right"), "{}", hint.message);
    let mut findings = crate::build::Findings::default();
    findings.push(hint);
    assert!(!findings.has_errors());

    let drill_only = |project: &mut Project, targets: &[&str]| {
        for op in &mut project.operations {
            if let Operation::Drill(drill) = op {
                drill.targets = targets.iter().map(|id| InstanceId::new(*id)).collect();
            }
        }
    };
    let move_to = |project: &mut Project, id: &str, x: f64, y: f64| {
        let instance = project
            .instances
            .iter_mut()
            .find(|i| i.id.as_str() == id)
            .unwrap();
        instance.transform = Transform::translate(x, y);
    };

    // One pair is enough: i2 at (8, 8) and i3 at (52, 8), left to right.
    let mut pair = two_sided_project();
    drill_only(&mut pair, &["i2", "i3"]);
    assert_eq!(alignment_hint(&pair), None);
    // The same two are no pair front to back: (8, 8) turns to (8, 52).
    let mut other_flip = pair.clone();
    other_flip.stock.sides = Sides::Two {
        flip: Flip::FrontToBack,
    };
    let hint = alignment_hint(&other_flip).expect("a hint");
    assert!(hint.message.contains("front to back"), "{}", hint.message);
    // Within a hundredth of a millimetre is a pair; beyond it is not.
    let mut near = pair.clone();
    move_to(&mut near, "i3", 52.005, 8.0);
    assert_eq!(alignment_hint(&near), None);
    let mut off = pair.clone();
    move_to(&mut off, "i3", 52.02, 8.0);
    assert!(alignment_hint(&off).is_some());
    // A hole alone, though it is on the flip line, is no pair.
    let mut alone = pair.clone();
    drill_only(&mut alone, &["i2"]);
    move_to(&mut alone, "i2", 30.0, 8.0);
    assert!(alignment_hint(&alone).is_some());
    // Holes of two sizes are no pair.
    let mut sizes = pair.clone();
    let wider = FeatureDefinition {
        id: DefinitionId::new("d8"),
        name: "Wider hole".into(),
        shape: None,
        profiles: vec![Polyline::circle(Point::new(0.0, 0.0), 4.0)],
        model: None,
    };
    sizes
        .instances
        .iter_mut()
        .find(|i| i.id.as_str() == "i3")
        .unwrap()
        .definition = wider.id.clone();
    sizes.definitions.insert(wider.id.clone(), wider);
    assert!(alignment_hint(&sizes).is_some());
    // Not drilled: the Drill switched off, or cut from the bottom side.
    let mut disabled = pair.clone();
    for op in &mut disabled.operations {
        if let Operation::Drill(drill) = op {
            drill.enabled = false;
        }
    }
    assert!(alignment_hint(&disabled).is_some());
    let mut below = pair.clone();
    below.operations = below
        .operations
        .into_iter()
        .map(|op| match op {
            Operation::Drill(_) => op.with_face(Face::Bottom),
            other => other,
        })
        .collect();
    assert!(alignment_hint(&below).is_some());
    // One side: nothing to say.
    let mut one_sided = bare(60.0, 60.0, Flip::LeftToRight);
    one_sided.stock.sides = Sides::One;
    one_sided.operations.clear();
    one_sided.model_tabs.clear();
    assert_eq!(alignment_hint(&one_sided), None);

    // What `alignment_holes` gives, drilled, is a pair.
    for flip in FLIPS {
        let mut project = two_sided_project();
        project.stock.sides = Sides::Two { flip };
        let bare_project = bare(60.0, 60.0, flip);
        let holes = alignment_holes(&bare_project, 6.35).unwrap();
        for (id, at) in ["i2", "i3", "i4", "i5"].iter().zip(holes.centres()) {
            move_to(&mut project, id, at.x, at.y);
        }
        assert_eq!(alignment_hint(&project), None, "{flip:?}");
    }
}

/// The hint is one of `project_checks`' findings (so `check`, the
/// Warnings panel and the export read it), a hint by its code, and never
/// an error: a project with no pair is still written. With a pair, and
/// with one side, `project_checks` says nothing of it.
#[test]
fn project_checks_carries_the_hint() {
    let count = |project: &Project| {
        let findings = crate::build::project_checks(project, &[]);
        assert!(
            findings
                .errors
                .iter()
                .all(|f| f.code.as_deref() != Some(NO_ALIGNMENT_HOLES_CODE)),
            "{:?}",
            findings.errors
        );
        findings
            .warnings
            .iter()
            .filter(|f| f.code.as_deref() == Some(NO_ALIGNMENT_HOLES_CODE))
            .inspect(|f| {
                assert_eq!(f.tier, Tier::Hint);
                assert_eq!(f.field.as_deref(), Some("stock.sides"));
            })
            .count()
    };
    assert_eq!(Tier::of_warning_code(NO_ALIGNMENT_HOLES_CODE), Tier::Hint);
    assert_eq!(count(&bare(60.0, 60.0, Flip::LeftToRight)), 1);
    assert_eq!(count(&bare(60.0, 60.0, Flip::FrontToBack)), 1);
    assert_eq!(count(&two_sided_project()), 0);
    let mut one_sided = bare(60.0, 60.0, Flip::LeftToRight);
    one_sided.stock.sides = Sides::One;
    one_sided.operations.clear();
    one_sided.model_tabs.clear();
    assert_eq!(count(&one_sided), 0);
}
