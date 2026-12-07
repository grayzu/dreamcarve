// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! *Centre in thickness* (two-sided functional spec, capability 158;
//! `docs/specs/phase-7/two-sided-design.md`, "Linked models and
//! copies"): a model moved in Z, keeping its height, so that its edge
//! line, the line both sides cut to, is half way up the stock. Held on
//! the three generated two-faced shapes against their closed forms.

use dc_geometry::Point;
use dc_geometry::mesh::shapes::{self, TwoFaced};
use dc_job::JobError;
use dc_job::model::{ModelEdit, edit};
use dc_project::{Flip, Project, SideError, Sides};

use crate::common::{SPOON_AT, two_faced_project};

/// How near half the stock's thickness the closed form's edge line is
/// after centring, mm. The edge line is read from the mesh by
/// `dc_cam::surface::rim` (the rule both sides cut to) and the heights
/// are rounded to 10⁻⁶ mm. Measured: 0.0006 mm on the lens, under
/// 10⁻⁴ on the ball and 0.0035 on the spoon, whose two faces lean
/// differently beside the outline.
const CENTRED_MM: f64 = 0.01;

/// The closed form's edge line as one height, mm above the shape's own
/// lowest point: the mean of its height round the outline, each stretch
/// of the outline weighted by its length (the edge is straight between
/// two corners, so a stretch's mean is its ends' mean).
fn mean_edge_mm(shape: &TwoFaced) -> f64 {
    let edge = shape.edge_line();
    let lowest_mm = shape
        .mesh()
        .positions()
        .iter()
        .map(|p| p.z)
        .fold(f64::INFINITY, f64::min);
    let (mut sum, mut length_mm) = (0.0, 0.0);
    for (a, b) in edge.iter().zip(edge.iter().cycle().skip(1)) {
        let long_mm = a.xy().distance_to(b.xy());
        sum += long_mm * f64::midpoint(a.z, b.z);
        length_mm += long_mm;
    }
    sum / length_mm - lowest_mm
}

/// The three shapes, each in a stock with room to centre it, its model
/// placed `low_mm` above the bed: (what, shape, stock, where in plan).
/// A case: its name, the shape, the stock's size and where in plan.
type Case = (&'static str, TwoFaced, (f64, f64, f64), Point);

fn cases() -> Vec<Case> {
    let (ball, _) = shapes::ball_in_block();
    vec![
        (
            "lens",
            shapes::lens(14.0, 6.0, 3.0, 48, 8),
            (40.0, 40.0, 15.0),
            Point::new(20.0, 20.0),
        ),
        ("ball", ball, (60.0, 60.0, 26.0), Point::new(0.0, 0.0)),
        (
            "spoon",
            shapes::two_sided_spoon(),
            (270.0, 80.0, 36.0),
            Point::new(SPOON_AT.0, SPOON_AT.1),
        ),
    ]
}

/// The project of a case, turned over by `flip`, its model's lowest
/// point `low_mm` above the bed.
fn placed(shape: &TwoFaced, stock: (f64, f64, f64), at: Point, low_mm: f64, flip: Flip) -> Project {
    two_faced_project(shape, stock, at, low_mm, flip, 0.0)
}

fn centred(project: &Project) -> Result<Project, JobError> {
    edit(
        project,
        &project.models[0].id,
        &ModelEdit::CentreInThickness {
            instance: project.instances[0].id.clone(),
        },
    )
}

/// Capability 158, as the coordinator's brief has it: after *Centre in
/// thickness* the model's edge line (the closed form's, as one height)
/// is half way up the stock within [`CENTRED_MM`], so there is as much
/// stock above the line as below it; the model keeps its height; and a
/// second centring changes nothing. From a model low in the stock and
/// from one high in it, both flips.
#[test]
fn centring_puts_the_edge_line_half_way_up_and_is_idempotent() {
    for flip in [Flip::LeftToRight, Flip::FrontToBack] {
        for (what, shape, stock, at) in cases() {
            let thickness_mm = stock.2;
            let edge_mm = mean_edge_mm(&shape);
            for low_mm in [0.5, 2.0] {
                let mut project = placed(&shape, stock, at, low_mm, flip);
                let height_mm = {
                    let i = &project.instances[0];
                    i.z_top_mm.unwrap() - i.z_bottom_mm.unwrap()
                };
                // From above the middle too: the model as high as the
                // stock lets it stand.
                if low_mm > 1.0 {
                    let top = thickness_mm - 0.25;
                    project.instances[0].z_top_mm = Some(top);
                    project.instances[0].z_bottom_mm = Some(top - height_mm);
                }
                let case = format!("{what}, {flip:?}, from {low_mm}");
                let after = centred(&project).unwrap_or_else(|e| panic!("{case}: {e}"));
                let i = &after.instances[0];
                let (top, bottom) = (i.z_top_mm.unwrap(), i.z_bottom_mm.unwrap());
                let line_mm = bottom + edge_mm;
                let (above_mm, below_mm) = (thickness_mm - line_mm, line_mm);
                println!(
                    "measured: {case}: edge line at {line_mm:.4} of {thickness_mm}, \
                     {above_mm:.4} above and {below_mm:.4} below"
                );
                assert!(
                    (line_mm - thickness_mm / 2.0).abs() <= CENTRED_MM,
                    "{case}: the edge line is at {line_mm}"
                );
                assert!(
                    (above_mm - below_mm).abs() <= 2.0 * CENTRED_MM,
                    "{case}: {above_mm} above, {below_mm} below"
                );
                assert!(
                    ((top - bottom) - height_mm).abs() <= 2e-6,
                    "{case}: the height is kept: {} for {height_mm}",
                    top - bottom
                );
                assert!(top <= thickness_mm && bottom >= 0.0, "{case}: in the stock");
                // Nothing else moved.
                let mut same = after.clone();
                same.instances[0] = project.instances[0].clone();
                assert_eq!(same, project, "{case}: only the heights change");
                // Again: nothing to do.
                assert_eq!(centred(&after).unwrap(), after, "{case}: idempotent");
            }
        }
    }
}

/// What *Centre in thickness* refuses, with nothing changed: a project
/// with one side (the command is not offered there), a stock too thin
/// for the model centred on its edge line (the lens's edge is a third of
/// the way up it, so centred in 10 mm it would stand 1 mm above the
/// top), and an instance that is not the model's.
#[test]
fn centring_is_refused_with_one_side_and_where_the_model_would_not_fit() {
    let lens = shapes::lens(14.0, 6.0, 3.0, 48, 8);
    let mut one_sided = placed(
        &lens,
        (40.0, 40.0, 15.0),
        Point::new(20.0, 20.0),
        0.5,
        Flip::LeftToRight,
    );
    one_sided.stock.sides = Sides::One;
    assert!(matches!(
        centred(&one_sided),
        Err(JobError::Side(SideError::OneSided))
    ));

    let thin = placed(
        &lens,
        (40.0, 40.0, 10.0),
        Point::new(20.0, 20.0),
        0.5,
        Flip::LeftToRight,
    );
    let refused = centred(&thin).unwrap_err();
    let JobError::CentredOutOfStock {
        above_mm, below_mm, ..
    } = refused
    else {
        panic!("{refused:?}");
    };
    assert!((above_mm - 1.0).abs() < 0.01, "{above_mm}");
    assert!(below_mm.abs() < 1e-9, "{below_mm}");

    let project = placed(
        &lens,
        (40.0, 40.0, 15.0),
        Point::new(20.0, 20.0),
        0.5,
        Flip::LeftToRight,
    );
    let other = edit(
        &project,
        &project.models[0].id,
        &ModelEdit::CentreInThickness {
            instance: dc_project::InstanceId::new("nowhere"),
        },
    );
    assert!(
        matches!(other, Err(JobError::NotAnInstanceOf { .. })),
        "{other:?}"
    );
}
