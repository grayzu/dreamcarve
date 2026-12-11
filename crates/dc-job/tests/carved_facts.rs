// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Carved-inlay addendum, slice 58 (capability 213, 214): what the
//! window says under an Inlay's *On the model's surface*
//! ([`dc_job::surface_facts`]) for the star on the generated lens, and
//! the refusals of 214 located at the rows they stand under.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_cam::carved::male::{male_of, needs_of};
use dc_cam::test_support::relief::{LENS_HEIGHT_MM, MIDDLE, lens, place, star};
use dc_geometry::Transform;
use dc_project::test_support::sample_inlay;
use dc_project::{
    ClearanceStrategy, ClearingPass, CutDirection, Entry, InlayOp, InlaySurface, InstanceId,
    Operation, OperationId, Project, ToolId,
};

/// The lens with the star on it and an Inlay of it on the surface, 3 mm
/// deep, glue gap 0.5 mm, plug 3 mm, its male board `thickness_mm`.
fn lens_inlay(thickness_mm: Option<f64>) -> (Project, InlayOp) {
    let mut project = lens();
    place(
        &mut project,
        "star",
        None,
        vec![star(dc_geometry::Point::new(0.0, 0.0), 30.0)],
        Transform::translate(MIDDLE.x, MIDDLE.y),
        None,
    );
    let mut inlay = InlayOp {
        id: OperationId::new("inlay"),
        targets: vec![InstanceId::new("star")],
        tool: ToolId::new("t3"),
        depth_mm: Some(3.0),
        glue_gap_mm: Some(0.5),
        plug_depth_mm: Some(3.0),
        margin_mm: Some(5.0),
        clearing: vec![ClearingPass {
            tool: ToolId::new("t5"),
            strategy: ClearanceStrategy::Offset,
            direction: CutDirection::Climb,
            entry: Entry::Plunge,
        }],
        step_over_fraction: Some(0.4),
        safe_z_mm: 5.0,
        surface: Some(InlaySurface {
            models: vec![InstanceId::new("relief")],
            raise_mm: InlaySurface::RAISE_MM,
            margin_mm: None,
            clean_up_mm: None,
            flush_up: true,
        }),
        ..sample_inlay()
    };
    inlay.male_board.thickness_mm = thickness_mm;
    project.operations.push(Operation::Inlay(inlay.clone()));
    (project, inlay)
}

/// Capability 213: the facts of the star on the lens. The pocket's floor
/// lies `D` below the lens, so between 3 mm and the lens's height and
/// 3 mm below the stock top; the steepest slope under the star is under
/// the 30° V-bit's limit; the male board is the size the male is cut
/// on, whether or not its thickness is set, and the plug's back stands
/// where `min C + T − (D − G)` puts it.
#[test]
fn the_surface_group_says_the_floor_the_slope_and_the_male_board() {
    let (project, inlay) = lens_inlay(None);
    let facts = dc_job::surface_facts(&project, &inlay.id).expect("facts");
    assert!(facts.floor_mm.0 >= 3.0 - 1e-9, "{facts:?}");
    assert!(facts.floor_mm.1 <= LENS_HEIGHT_MM + 3.0, "{facts:?}");
    assert!(facts.floor_mm.0 < facts.floor_mm.1, "{facts:?}");
    assert!(facts.steepest_deg > 0.0 && facts.steepest_deg < facts.limit_deg);
    assert!((facts.limit_deg - (90.0 - 15.0 - 5.0)).abs() < 1e-9);
    let male = facts.male.expect("the male board");
    assert!(!male.too_thin);
    assert_eq!(male.back_above_mm, None, "no thickness set");

    let (project, inlay) = lens_inlay(Some(19.0));
    let facts = dc_job::surface_facts(&project, &inlay.id).unwrap();
    let cut = male_of(&project, &inlay).unwrap();
    let needs = needs_of(&project, &inlay).unwrap();
    let male = facts.male.unwrap();
    assert_eq!(male.thickness_mm, cut.needed_thickness_mm);
    assert_eq!(needs.c_range_mm, cut.c_range_mm);
    assert_eq!(male.width_mm, cut.board.board.width_mm);
    assert_eq!(male.height_mm, cut.board.board.height_mm);
    let back = male.back_above_mm.unwrap();
    assert!((back - (cut.c_range_mm.0 + 19.0 - 2.5 - 19.0)).abs() < 1e-9);

    let (project, inlay) = lens_inlay(Some(male.thickness_mm - 1.0));
    assert!(
        dc_job::surface_facts(&project, &inlay.id)
            .unwrap()
            .male
            .unwrap()
            .too_thin
    );
}

/// Capability 214 in the window: an Inlay on the surface before the
/// finish is refused at its surface, where the window shows it under
/// the switch; a male board too thin at its thickness.
#[test]
fn the_refusals_stand_under_their_rows() {
    let (mut project, _) = lens_inlay(Some(19.0));
    let inlay = project.operations.pop().unwrap();
    project.operations.insert(0, inlay);
    let generated = dc_job::generate_operation(&project, &OperationId::new("inlay"));
    let error = generated.findings.errors.first().expect("refused");
    assert!(
        error.message.contains("carve the surface first"),
        "{error:?}"
    );
    assert_eq!(error.field.as_deref(), Some("operations[inlay].surface"));

    let (project, inlay) = lens_inlay(Some(10.0));
    let needed = needs_of(&project, &inlay).unwrap().needed_thickness_mm;
    assert!(needed > 10.0);
    let generated = dc_job::generate_operation(&project, &inlay.id);
    let error = generated
        .findings
        .errors
        .iter()
        .find(|e| e.message.contains("needs a male board at least"))
        .expect("too thin");
    assert_eq!(
        error.field.as_deref(),
        Some("operations[inlay].male_board.thickness_mm")
    );
}
