// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! An oval imported from SVG or DXF is cut as a drawn one is: with arcs
//! (after the maintainer's request of 2026-12-01: "Having different
//! behavior for ovals depending on how they were created will be
//! confusing for a user"; `docs/specs/phase-1/design.md`, "SVG import").

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_cam::test_support::assert_safe;
use dc_cam::{MoveKind, generate_profile};
use dc_geometry::Polyline;
use dc_import::{DxfImportOptions, SvgImportOptions, import_dxf, import_svg};
use dc_project::Operation;
use dc_project::test_support::sample_project;

/// An ellipse 60 × 30 on a 100 mm page, centred at (50, 50).
const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><ellipse cx="50" cy="50" rx="30" ry="15"/></svg>"#;

/// The same ellipse as a DXF ELLIPSE, in millimetres.
const DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
                   0\nSECTION\n2\nENTITIES\n0\nELLIPSE\n8\noval\n10\n50.0\n20\n50.0\n30\n0.0\n\
                   11\n30.0\n21\n0.0\n31\n0.0\n40\n0.5\n41\n0.0\n42\n6.283185307179586\n\
                   0\nENDSEC\n0\nEOF\n";

/// The sample project's rectangle swapped for `profile`, placed as the
/// rectangle is (10, 10 on), cut Outside by its Profile with no tabs.
fn cut(profile: Polyline) -> (dc_project::Project, Operation) {
    let mut project = sample_project();
    let definition = project.definitions.values_mut().next().unwrap();
    definition.profiles = vec![profile];
    let Operation::Profile(mut op) = project.operations[0].clone() else {
        panic!("the sample's operation is a Profile");
    };
    op.tabs = None;
    project.operations = vec![Operation::Profile(op.clone())];
    (project, Operation::Profile(op))
}

/// An imported ellipse, from SVG and from DXF, is cut with arcs: every
/// cutting move at depth is a G2 or G3, the run passes the safety
/// checks (safe Z, plunges at the plunge rate, feeds the tool's, nothing
/// below the stock's bottom), and the lap is the ellipse widened by the
/// tool's radius all round.
#[test]
fn an_imported_ellipse_is_cut_with_arcs() {
    let svg = import_svg(SVG.as_bytes(), &SvgImportOptions::new())
        .unwrap()
        .0;
    let dxf = import_dxf(DXF.as_bytes(), &DxfImportOptions::new())
        .unwrap()
        .0;
    for (source, profile) in [
        ("svg", svg.definitions[0].profiles[0].clone()),
        ("dxf", dxf.definitions[0].profiles[0].clone()),
    ] {
        let (project, op) = cut(profile);
        let Operation::Profile(profile_op) = &op else {
            unreachable!()
        };
        let (toolpath, warnings) = generate_profile(&project, profile_op).unwrap();
        assert!(warnings.is_empty(), "{source}: {warnings:?}");
        assert_safe(&toolpath, &project, &op);
        let top_mm = project.stock.thickness_mm.unwrap();
        let mut previous = toolpath.moves[0].to;
        let (mut arcs, mut lines) = (0, 0);
        let (mut min_x, mut max_x) = (f64::INFINITY, f64::NEG_INFINITY);
        for m in &toolpath.moves {
            let level = (m.to.z - previous.z).abs() < 1e-9;
            let moved = (m.to.x - previous.x).hypot(m.to.y - previous.y) > 1e-9;
            if level && moved && m.to.z < top_mm {
                match m.kind {
                    MoveKind::ArcCw { .. } | MoveKind::ArcCcw { .. } => arcs += 1,
                    MoveKind::Linear => lines += 1,
                    _ => {}
                }
                min_x = min_x.min(m.to.x);
                max_x = max_x.max(m.to.x);
            }
            previous = m.to;
        }
        assert_eq!(lines, 0, "{source}: every cutting move at depth is an arc");
        assert!(arcs > 0, "{source}");
        // 60 wide, widened by the 6.35 mm tool, within the tolerance; the
        // arcs' ends need not land on the widest point.
        assert!(
            max_x - min_x <= 60.0 + 6.35 + 0.02,
            "{source}: {min_x}..{max_x}"
        );
        assert!(
            max_x - min_x >= 60.0 + 6.35 - 0.5,
            "{source}: {min_x}..{max_x}"
        );
    }
}
