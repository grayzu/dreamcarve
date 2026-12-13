// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! S17 for an Inlay side (#436; `docs/specs/phase-3/design.md`, "Safety
//! pass", the S17 bullet; security review H4).
//!
//! The female is held as a V-Carve of its design with a flat depth `D`
//! from the stock top. The male is held to the surround of its targets
//! mirrored about their bounding box's centre line, re-derived here with
//! `dc_geometry` alone, from a start plane `D − G` below the stock top,
//! with its flank engaged from the stock top.
//!
//! The hand-written programs cut a male of a 30 × 10 mm rectangle (X 10
//! to 40, Y 20 to 30) and a 6 mm square (X 70 to 76, Y 20 to 26) on 12 mm
//! stock, stock-top origin (machine Z is project Z less 12), with the 90°
//! 6.35 mm V-bit `t2` (slope 1, cone 3.175 mm). The targets span X 10 to
//! 76, so the mirror line is X 43: the rectangle is mirrored to X 46 to 76
//! and the square to X 10 to 16.

use super::*;
use crate::emit::{EmitOp, ProgramSplit, emit_programs};
use crate::parse::{CycleModel, parse_program_with};
use dc_cam::RunLabel;
use dc_geometry::{Polyline, Transform, Vertex};
use dc_project::test_support::{
    line_art_inlay, line_art_project, line_art_v_carve, tool_6_35_upcut, tool_v_bit_90,
};
use dc_project::{
    Board, ClearanceStrategy, ClearingPass, CutDirection, DefinitionId, Entry, FeatureDefinition,
    FeatureInstance, InlayOp, InstanceId, MachiningOrder, MaleBoard, OperationId, Stock, ToolId,
    ToolKind,
};
use std::collections::BTreeMap;

const DATE: &str = "2026-10-30";

/// A `width` × `height` × 12 mm project with one instance `i1` of
/// `profiles`, the 90° V-bit `t2`, a 60° one `t5` and a 3.175 mm end mill
/// `t3`, and no operations.
pub(super) fn drawn(profiles: Vec<Polyline>, width_mm: f64, height_mm: f64) -> Project {
    let mut p = sample_project();
    p.stock = Stock {
        width_mm,
        height_mm,
        thickness_mm: Some(12.0),
        sides: dc_project::Sides::One,
    };
    let def = FeatureDefinition {
        id: DefinitionId::new("d1"),
        name: "Design".into(),
        shape: None,
        profiles,
        model: None,
    };
    p.instances = vec![FeatureInstance {
        id: InstanceId::new("i1"),
        definition: def.id.clone(),
        transform: Transform::IDENTITY,
        name: "Design".into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: None,
        z_bottom_mm: None,
    }];
    p.definitions = BTreeMap::from([(def.id.clone(), def)]);
    p.tools.push(tool_v_bit_90());
    p.tools.push(Tool {
        id: ToolId::new("t5"),
        name: "60° V-bit".into(),
        cutter: ToolKind::VBit {
            included_angle_deg: 60.0,
        },
        ..tool_v_bit_90()
    });
    p.tools.push(Tool {
        id: ToolId::new("t3"),
        name: "3.175 mm end mill".into(),
        diameter_mm: 3.175,
        step_down_mm: Some(1.0),
        ..tool_6_35_upcut()
    });
    p.operations.clear();
    p
}

/// The rectangle and the square of the hand-written programs.
pub(super) fn two_shapes() -> Project {
    drawn(
        vec![
            Polyline::rect(Point::new(10.0, 20.0), 30.0, 10.0),
            Polyline::rect(Point::new(70.0, 20.0), 6.0, 6.0),
        ],
        100.0,
        60.0,
    )
}

/// An Inlay `o1` of `i1` with `tool`, for the tests of one board (#498):
/// on [`Board::Male`] its male board is measured, the stock's size and
/// 12 mm thick (a version 24 male file's, migrated), on [`Board::Female`]
/// unset; `depth_mm` 2, `glue_gap_mm` 0.5 (start plane 1.5 mm below the
/// stock top), `plug_depth_mm` `plug`, `margin_mm` `margin`.
pub(super) fn inlay(side: Board, tool: &str, plug_mm: f64, margin_mm: f64) -> InlayOp {
    InlayOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o1"),
        name: "Inlay".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new(tool),
        male_board: match side {
            Board::Female => MaleBoard::default(),
            Board::Male => MaleBoard {
                width_mm: None,
                height_mm: None,
                thickness_mm: Some(12.0),
            },
        },
        depth_mm: Some(2.0),
        glue_gap_mm: Some(0.5),
        plug_depth_mm: Some(plug_mm),
        margin_mm: Some(margin_mm),
        outline_rounding_mm: None,
        boundary: Vec::new(),
        clearing: Vec::new(),
        depth_passes: dc_project::DepthPasses::FullStepsFirst,
        step_over_fraction: Some(0.4),
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm: 5.0,
        cut_out: None,
        face: dc_project::Face::Top,
        surface: None,
    }
}

/// The board a one-board test cuts `op` on ([`inlay`], #498): the male
/// when its male board is measured, else the female. The male board is
/// the stock's size and thickness, so the project is its own.
pub(super) fn board_of(op: &InlayOp) -> Board {
    if op.cuts_male() {
        Board::Male
    } else {
        Board::Female
    }
}

/// S9 and S17 alone on hand-written `text`, as the V-bit's run of `op` in
/// `project` (which gains `op`).
pub(super) fn check_male(text: &str, project: &Project, op: &InlayOp) -> Result<(), ExportError> {
    let board = board_of(op);
    let mut project = project.clone();
    project.operations = vec![Operation::Inlay(op.clone())];
    let tool = project
        .tools
        .iter()
        .find(|t| t.id == op.tool)
        .cloned()
        .expect("the tool");
    let op = Operation::Inlay(op.clone());
    let post = project.post_processor.resolve().unwrap();
    let transform = MachineTransform::new(&project, &post).unwrap();
    let blocks = parse_program_with(text, &CycleModel::of(&post)).unwrap();
    let (material, tabs) = Material::held_run(&project, &op, &RunLabel::Main, &tool, board);
    let toolpath = Toolpath::default();
    let span = OpSpan {
        op: &op,
        tool: &tool,
        toolpath: &toolpath,
        material: &material,
        tabs: &tabs,
        lines: 1..text.lines().count() + 1,
    };
    let tolerances = Tolerances {
        flatten_mm: project.flatten_tolerance_mm,
        arc_fit_mm: project.arc_fit_tolerance_mm,
    };
    material::check(&blocks, &post, &transform, tolerances, &span)
}

/// A program that rapids to (`x`, `y`) at Z 5, down to Z 1 (the stock
/// top plus the entry clearance), runs `cuts` and lifts.
pub(super) fn program_at(x: f64, y: f64, cuts: &str) -> String {
    format!("G21 G90\nG54\nG0 Z5\nX{x} Y{y}\nG0 Z1\n{cuts}G0 Z5\n")
}

#[track_caller]
pub(super) fn assert_cone_off(result: Result<(), ExportError>, line: usize) {
    assert!(
        matches!(result, Err(ExportError::ConeOffMaterial { line: l, .. }) if l == line),
        "expected ConeOffMaterial at line {line}: {result:?}"
    );
}

/// Generates `op` in `project` (which gains it) and emits every run of
/// it, one program per tool, through the whole safety pass.
pub(super) fn export_inlay(project: &Project, op: &InlayOp) -> Result<Vec<String>, ExportError> {
    let mut project = project.clone();
    project.operations = vec![Operation::Inlay(op.clone())];
    let (runs, _) = dc_cam::generate_inlay_board(&project, op, board_of(op))
        .unwrap_or_else(|e| panic!("the inlay generates: {e}\n{e:?}"));
    let ops: Vec<EmitOp> = runs
        .into_iter()
        .map(|run| EmitOp {
            op: Operation::Inlay(op.clone()),
            tool: project
                .tools
                .iter()
                .find(|t| t.id == run.tool)
                .cloned()
                .expect("the run's tool"),
            toolpath: run.toolpath,
            holes: None,
            label: run.label,
            board: run.board,
            face: dc_project::Face::Top,
        })
        .collect();
    let (programs, _) = emit_programs(&project, &ops, ProgramSplit::ProgramPerTool, DATE)?;
    Ok(programs.into_iter().map(|p| p.text).collect())
}

/// The inlay test part's star at half size, 30 mm tip to tip, with a
/// 6 mm circle in its middle, centred at (30, 30) on 60 × 60 mm stock.
pub(super) fn small_star() -> Project {
    let inner = 6.0 * std::f64::consts::FRAC_1_SQRT_2;
    let points = [
        (15.0, 0.0),
        (inner, inner),
        (0.0, 15.0),
        (-inner, inner),
        (-15.0, 0.0),
        (-inner, -inner),
        (0.0, -15.0),
        (inner, -inner),
    ];
    let star = Polyline::new(
        points
            .iter()
            .map(|&(x, y)| Vertex::line(x + 30.0, y + 30.0))
            .collect(),
        true,
    );
    drawn(
        vec![star, Polyline::circle(Point::new(30.0, 30.0), 3.0)],
        60.0,
        60.0,
    )
}

/// Every generated Inlay passes S17 and the clearing-run S9 through the
/// whole safety pass: the small star's female and male with the 60° bit,
/// each with and without a clearing pass, and the two shapes' male,
/// whose mirror moves them, with the 90° bit.
#[test]
fn generated_inlays_pass_s17() {
    let star = small_star();
    let pass = ClearingPass {
        tool: ToolId::new("t3"),
        strategy: ClearanceStrategy::Offset,
        direction: CutDirection::Climb,
        entry: Entry::Plunge,
    };
    for side in [Board::Female, Board::Male] {
        for clearing in [Vec::new(), vec![pass.clone()]] {
            let op = InlayOp {
                clearing: clearing.clone(),
                ..inlay(side, "t5", 1.0, 4.0)
            };
            let programs =
                export_inlay(&star, &op).unwrap_or_else(|e| panic!("{side:?} {clearing:?}: {e}"));
            assert_eq!(programs.len(), 1 + clearing.len(), "{side:?}");
        }
    }
    let male = inlay(Board::Male, "t2", 1.0, 3.0);
    export_inlay(&two_shapes(), &male).unwrap_or_else(|e| panic!("two shapes: {e}"));
    // #448: open, rounded band edges: the small star's male with the end
    // mill's pass (its 4 mm margin has room for it) rounded by 3 mm, and
    // the two shapes' male rounded by 20 mm, which joins their bands.
    for (project, op) in [
        (
            star.clone(),
            InlayOp {
                clearing: vec![pass.clone()],
                outline_rounding_mm: Some(3.0),
                ..inlay(Board::Male, "t5", 1.0, 4.0)
            },
        ),
        (
            two_shapes(),
            InlayOp {
                clearing: vec![pass.clone()],
                outline_rounding_mm: Some(20.0),
                ..inlay(Board::Male, "t2", 1.0, 6.0)
            },
        ),
    ] {
        let programs = export_inlay(&project, &op).unwrap_or_else(|e| panic!("{op:?}: {e}"));
        assert_eq!(programs.len(), 2);
    }
}

/// #478: with the bench's narrow bits, 15° and 30°, the generator draws
/// the plug's arcs and the floor's trace finer than the flatten tolerance
/// (`dc_geometry::wall_tolerance_mm`), and the safety pass re-derives the
/// male's surround as finely. The small star's female and male, its
/// circle a hole of the design, each with and without the end mill's
/// clearing pass, pass the whole safety pass.
#[test]
fn narrow_bit_inlays_pass_the_safety_pass() {
    let pass = ClearingPass {
        tool: ToolId::new("t3"),
        strategy: ClearanceStrategy::Offset,
        direction: CutDirection::Climb,
        entry: Entry::Plunge,
    };
    for angle_deg in [15.0, 30.0] {
        let mut star = small_star();
        star.tools.push(Tool {
            id: ToolId::new("t6"),
            name: format!("{angle_deg}° V-bit"),
            cutter: ToolKind::VBit {
                included_angle_deg: angle_deg,
            },
            ..tool_v_bit_90()
        });
        for side in [Board::Female, Board::Male] {
            for clearing in [Vec::new(), vec![pass.clone()]] {
                let op = InlayOp {
                    clearing: clearing.clone(),
                    ..inlay(side, "t6", 1.0, 4.0)
                };
                let programs = export_inlay(&star, &op)
                    .unwrap_or_else(|e| panic!("{angle_deg}° {side:?} {clearing:?}: {e}"));
                assert_eq!(programs.len(), 1 + clearing.len(), "{side:?}");
            }
        }
    }
}

/// `vcarve::line_art_regions_carve`, through the whole safety pass (#463):
/// the line-art design (`dc_project::test_support::line_art_project`:
/// ridges of 0.2, 0.5 and 1 mm, small enclosed regions, lines that end
/// inside a region) carved as a female and a male Inlay, each with its
/// clearing pass, and as a plain V-Carve with a flat floor. Every program
/// passes S1–S19. Before #463 none generated: "would cut 0.0000 mm past a
/// wall", a chain's stretch across the tip of a line's end at the stock
/// top.
#[test]
fn generated_line_art_passes_the_safety_pass() {
    let project = line_art_project();
    for side in [Board::Female, Board::Male] {
        let programs = export_inlay(&project, &line_art_inlay(side))
            .unwrap_or_else(|e| panic!("the {side:?} line art: {e}"));
        assert_eq!(
            programs.len(),
            2,
            "{side:?}: the V-bit's and the end mill's"
        );
    }
    let carve = line_art_v_carve();
    let mut project = project;
    project.operations = vec![Operation::VCarve(carve.clone())];
    let (runs, _) = dc_cam::generate_vcarve(&project, &carve)
        .unwrap_or_else(|e| panic!("the line art's V-Carve generates: {e}\n{e:?}"));
    let ops: Vec<EmitOp> = runs
        .into_iter()
        .map(|run| EmitOp {
            op: Operation::VCarve(carve.clone()),
            tool: project
                .tools
                .iter()
                .find(|t| t.id == run.tool)
                .cloned()
                .expect("the run's tool"),
            toolpath: run.toolpath,
            holes: None,
            label: run.label,
            board: run.board,
            face: dc_project::Face::Top,
        })
        .collect();
    let (programs, _) = emit_programs(&project, &ops, ProgramSplit::ProgramPerTool, DATE)
        .unwrap_or_else(|e| panic!("the line art's V-Carve: {e}"));
    assert_eq!(programs.len(), 1);
}

/// `inlay::rounded_male_over_wide_gaps_clears_only_the_band`, through the
/// whole safety pass (#466): the male of several curved shapes apart
/// (`dc_project::test_support::blobs_project`), its 16 mm margin rounded
/// by 25 mm, with the end mill's clearing pass. Both programs pass S1–S19.
/// Before #466 it did not generate: its clearing run "would cut 737 mm²
/// outside the material".
#[test]
fn generated_rounded_male_passes_the_safety_pass() {
    let programs = export_inlay(
        &dc_project::test_support::blobs_project(),
        &dc_project::test_support::blobs_male_inlay(),
    )
    .unwrap_or_else(|e| panic!("the rounded male: {e}"));
    assert_eq!(programs.len(), 2, "the end mill's and the V-bit's");
}

// #448: the male's band with an open, rounded outer edge.

/// A clearing pass with the 3.175 mm end mill `t3`, which fits the two
/// shapes' 6 mm band on the 90° bit (`M − P·s` = 5 mm), so the band's
/// edge is open.
pub(super) fn edge_pass() -> ClearingPass {
    ClearingPass {
        tool: ToolId::new("t3"),
        strategy: ClearanceStrategy::Offset,
        direction: CutDirection::Climb,
        entry: Entry::Plunge,
    }
}

/// #448: the band's rounding comes from the project. The two shapes'
/// male (margin 6, `P` 1, the 90° bit) with the end mill's pass: its
/// mirrored square (X 10 to 16) and rectangle (X 46 to 76) are 30 mm
/// apart, so their plain bands leave an 18 mm gap, which a 20 mm rounding
/// fills. A V-bit cut across the gap's middle at the floor, Z −2.5, 14 mm
/// from both shapes, is in the rounded band (its cone 2.5 mm wide at the
/// stock top, more than 4 mm from the band's edge) and passes; with no
/// rounding it is off the material and fails S17.
#[test]
fn male_band_rounding_is_derived_from_the_project() {
    let project = two_shapes();
    let rounded = InlayOp {
        clearing: vec![edge_pass()],
        outline_rounding_mm: Some(20.0),
        ..inlay(Board::Male, "t2", 1.0, 6.0)
    };
    let cut = program_at(30.0, 23.0, "G1 Z-2.5 F300\nX32 F1000\n");
    check_male(&cut, &project, &rounded).unwrap();
    let plain = InlayOp {
        outline_rounding_mm: None,
        ..rounded
    };
    assert_cone_off(check_male(&cut, &project, &plain), 6);
}

/// #448: with an open edge the board beyond the band's edge `B` stands
/// to the stock top, so the V-bit's cone may not cross `B` below it. The
/// two shapes' male, margin 6, with the end mill's pass: `B` runs 6 mm
/// below the mirrored rectangle, at Y 14. A V-bit cut at the floor, Z
/// −2.5, whose cone is 2.5 mm wide at the stock top, fails S17 at Y 15.5,
/// 1.5 mm from `B`, and passes at Y 17. Without the pass the edge is a V
/// wall, held at the start plane only, where the cone is 1 mm wide, so
/// the cut at Y 15.5 passes.
#[test]
fn v_bit_across_the_open_edge_fails_s17() {
    let project = two_shapes();
    let open = InlayOp {
        clearing: vec![edge_pass()],
        ..inlay(Board::Male, "t2", 1.0, 6.0)
    };
    let at = |y: f64| program_at(56.0, y, "G1 Z-2.5 F300\nX57 F1000\n");
    check_male(&at(17.0), &project, &open).unwrap();
    assert_cone_off(check_male(&at(15.5), &project, &open), 6);
    let v_wall = inlay(Board::Male, "t2", 1.0, 6.0);
    check_male(&at(15.5), &project, &v_wall).unwrap();
}

/// #448, #461: with an open edge the floor ring runs from the plug's
/// foot, 1 mm below the mirrored rectangle (Y 19), to the band's edge
/// `B`, 6 mm below it (Y 14), and the cut-out runs on `B` inset by the
/// 3.175 mm end mill's radius, at Y 15.5875, its edge on `B`. There it
/// passes. In the ring but off that path, at Y 16.5 (near the ring's
/// middle, where the cut-out ran before #461), it fails S9, as it does at
/// Y 15.4, where its footprint crosses `B`, and at Y 17.6, near the
/// plug's foot. Without the clearing pass the edge is a V wall, its ring
/// 1 to 5 mm below, and the path is `B` inset by `P·s + r`, at Y 16.5875:
/// that passes, and Y 15.8 and the open edge's path are off it.
#[test]
fn cut_out_off_the_open_edge_ring_fails() {
    let project = two_shapes();
    let open = InlayOp {
        clearing: vec![edge_pass()],
        cut_out: Some(cut_out(None)),
        ..inlay(Board::Male, "t2", 1.0, 6.0)
    };
    let label = RunLabel::CutOut(ToolId::new("t3"));
    let at = |y: f64| program_at(55.0, y, "G1 Z-12.2 F300\nX60 F1000\n");
    check_run(&at(15.5875), &project, &open, &label, "t3").unwrap();
    for y in [16.5, 15.4, 17.6] {
        assert_off(check_run(&at(y), &project, &open, &label, "t3"), 6);
    }
    let v_wall = InlayOp {
        clearing: Vec::new(),
        ..open
    };
    check_run(&at(16.5875), &project, &v_wall, &label, "t3").unwrap();
    for y in [15.8, 15.5875] {
        assert_off(check_run(&at(y), &project, &v_wall, &label, "t3"), 6);
    }
}

/// The male's surround is the targets' mirrored about X 43, not as drawn:
/// a cut 1.5 mm below the rectangle as drawn, at X 30, is off its
/// material, and the same cut below the mirrored rectangle, at X 56, is
/// in it. Both are 0.5 mm below the start plane, a 0.5 mm disc 1.5 mm
/// from the rectangle and from the surround's edge.
#[test]
fn male_surround_is_derived_from_the_mirrored_targets() {
    let project = two_shapes();
    let op = inlay(Board::Male, "t2", 1.0, 3.0);
    let cut = "G1 Z-2 F300\nX{x} F1000\n";
    let at = |x: f64| program_at(x, 18.5, &cut.replace("{x}", &format!("{}", x + 1.0)));
    check_male(&at(56.0), &project, &op).unwrap();
    assert_cone_off(check_male(&at(30.0), &project, &op), 6);
}

/// Security review H4: the male's flank is engaged from the stock top,
/// not from its start plane, 1.5 mm below it. With a 2.5 mm plug depth
/// and a 6 mm margin, a cut 2 mm below the start plane (machine Z −3.5)
/// fits the cone's disc but engages 3.5 mm of the 3.175 mm cone and
/// fails; one at Z −3 engages 3 mm and passes. From the start plane both
/// would be within it.
#[test]
fn male_shank_check_counts_from_the_stock_top() {
    let project = two_shapes();
    let op = inlay(Board::Male, "t2", 2.5, 6.0);
    let at = |z: f64| program_at(56.0, 17.0, &format!("G1 Z{z} F300\nX57 F1000\n"));
    check_male(&at(-3.0), &project, &op).unwrap();
    match check_male(&at(-3.5), &project, &op) {
        Err(ExportError::ConeHeightExceeded {
            line: 6,
            engaged_mm,
            cone_mm,
            ..
        }) => {
            assert!((engaged_mm - 3.5).abs() < 1e-6, "{engaged_mm}");
            assert!((cone_mm - 3.175).abs() < 1e-9, "{cone_mm}");
        }
        other => panic!("expected ConeHeightExceeded at line 6: {other:?}"),
    }
}

/// The plug is the mirrored design: a cut inside the mirrored rectangle
/// (X 60, Y 25) fails S17, as does a cut in its surround that runs
/// sideways above the male's start plane, which is not the stock top.
#[test]
fn male_cut_inside_the_plug_fails_s17() {
    let project = two_shapes();
    let op = inlay(Board::Male, "t2", 1.0, 3.0);
    assert_cone_off(
        check_male(
            &program_at(60.0, 25.0, "G1 Z-2 F300\nX61 F1000\n"),
            &project,
            &op,
        ),
        6,
    );
    assert_cone_off(
        check_male(
            &program_at(56.0, 18.5, "G1 Z-1 F300\nX57 F1000\n"),
            &project,
            &op,
        ),
        7,
    );
}

// Format 23 (#443): a male's cut-out run is held to the floor ring.

/// A cut-out with the 3.175 mm end mill `t3` and `tabs`, 0.2 mm
/// through.
pub(super) fn cut_out(tabs: Option<dc_project::TabSpec>) -> dc_project::InlayCutOut {
    dc_project::InlayCutOut {
        tool: ToolId::new("t3"),
        tabs,
        through_cut_allowance_mm: 0.2,
    }
}

/// Four rect tabs 4 mm wide and 2 mm tall.
pub(super) fn four_tabs() -> dc_project::TabSpec {
    dc_project::TabSpec {
        placement: dc_project::TabPlacement::Count { count: 4 },
        width_mm: 4.0,
        height_mm: 2.0,
        shape: dc_project::TabShape::Rect,
        on_holes: false,
        avoid_corners: true,
    }
}

/// S9 alone on hand-written `text`, as run `label` of `op` cut with
/// `tool` in `project` (which gains `op`).
pub(super) fn check_run(
    text: &str,
    project: &Project,
    op: &InlayOp,
    label: &RunLabel,
    tool: &str,
) -> Result<(), ExportError> {
    let board = board_of(op);
    let mut project = project.clone();
    project.operations = vec![Operation::Inlay(op.clone())];
    let tool = project
        .tools
        .iter()
        .find(|t| t.id.as_str() == tool)
        .cloned()
        .expect("the tool");
    let op = Operation::Inlay(op.clone());
    let post = project.post_processor.resolve().unwrap();
    let transform = MachineTransform::new(&project, &post).unwrap();
    let blocks = parse_program_with(text, &CycleModel::of(&post)).unwrap();
    let (material, tabs) = Material::held_run(&project, &op, label, &tool, board);
    let toolpath = Toolpath::default();
    let span = OpSpan {
        op: &op,
        tool: &tool,
        toolpath: &toolpath,
        material: &material,
        tabs: &tabs,
        lines: 1..text.lines().count() + 1,
    };
    let tolerances = Tolerances {
        flatten_mm: project.flatten_tolerance_mm,
        arc_fit_mm: project.arc_fit_tolerance_mm,
    };
    material::check(&blocks, &post, &transform, tolerances, &span)
}

#[track_caller]
pub(super) fn assert_off(result: Result<(), ExportError>, line: usize) {
    assert!(
        matches!(result, Err(ExportError::OffMaterial { line: l, .. }) if l == line),
        "expected OffMaterial at line {line}: {result:?}"
    );
}

/// #443, #461: the two shapes' male with the 90° bit, `P` 1 and a 6 mm
/// margin, no clearing pass: its floor ring runs from 1 mm to 5 mm off the
/// mirrored rectangle (X 46 to 76, Y 20 to 30), the band's V wall's foot,
/// and the cut-out's path is the band's edge `B` (6 mm off) inset by
/// `P·s + r` = 2.5875 mm: 3.4125 mm below the rectangle, Y 16.5875. A cut-out
/// there, through the board, passes. One 3 mm below it, in the ring's
/// middle, where the cut-out ran before #461, is off the path; 1.5 mm or
/// 4.5 mm below it, its footprint crosses the plug's wall or the band's
/// V wall; below the rectangle as drawn (X 20) it is off the ring: each
/// fails S9 at the cut. A cut-out run with another tool than the
/// cut-out's, or of an Inlay with no cut-out, is unresolved.
#[test]
fn cut_out_off_the_floor_ring_fails() {
    let project = two_shapes();
    let op = InlayOp {
        cut_out: Some(cut_out(None)),
        ..inlay(Board::Male, "t2", 1.0, 6.0)
    };
    let label = RunLabel::CutOut(ToolId::new("t3"));
    let at = |x: f64, y: f64| program_at(x, y, &format!("G1 Z-12.2 F300\nX{} F1000\n", x + 5.0));
    check_run(&at(55.0, 16.5875), &project, &op, &label, "t3").unwrap();
    for (x, y) in [(55.0, 17.0), (55.0, 18.5), (55.0, 15.5), (20.0, 16.5875)] {
        assert_off(check_run(&at(x, y), &project, &op, &label, "t3"), 6);
    }
    // Below the ring the cut is held by S1, not S9: one deeper is still in
    // the ring.
    let deeper = program_at(55.0, 16.5875, "G1 Z-13 F300\nX60 F1000\n");
    check_run(&deeper, &project, &op, &label, "t3").unwrap();
    // The wrong tool, or no cut-out.
    assert_off(
        check_run(&at(55.0, 16.5875), &project, &op, &label, "t2"),
        6,
    );
    let without = inlay(Board::Male, "t2", 1.0, 6.0);
    assert_off(
        check_run(&at(55.0, 16.5875), &project, &without, &label, "t3"),
        6,
    );
    let female = InlayOp {
        male_board: MaleBoard::default(),
        ..op.clone()
    };
    assert_off(
        check_run(&at(55.0, 16.5875), &project, &female, &label, "t3"),
        6,
    );
}

/// #443: the cut-out leaves its tabs as a Profile does: a plunge on its
/// path at a tab's centre (where its request places it on the path this
/// pass derives) below the tab's top fails S9; one beside the tab, and
/// one at the tab that stops on its top, pass.
#[test]
fn cut_out_plunge_into_a_tab_fails() {
    let mut project = two_shapes();
    let op = InlayOp {
        cut_out: Some(cut_out(Some(four_tabs()))),
        ..inlay(Board::Male, "t2", 1.0, 6.0)
    };
    project.operations = vec![Operation::Inlay(op.clone())];
    let label = RunLabel::CutOut(ToolId::new("t3"));
    let tool = project
        .tools
        .iter()
        .find(|t| t.id.as_str() == "t3")
        .cloned()
        .expect("the end mill");
    let operation = Operation::Inlay(op.clone());
    assert_eq!(
        material::run_tab_spines(&project, &operation, &label, &tool, Board::Male)
            .expect("the tabs resolve")
            .len(),
        7,
        "four round the rectangle; three round the square, whose 45 mm path (#461) is too short for four"
    );
    // The tabs as placing the cut-out's request finds them.
    let design: Vec<dc_geometry::Contour> = [
        Polyline::rect(Point::new(46.0, 20.0), 30.0, 10.0),
        Polyline::rect(Point::new(10.0, 20.0), 6.0, 6.0),
    ]
    .into_iter()
    .map(|p| dc_geometry::Contour::new(p).expect("a contour"))
    .collect();
    let (design, _) = dc_geometry::nest(design).expect("nests");
    // #461: the band's edge, 6 mm out, inset by `P·s + r`, its V wall's
    // foot plus the end mill's radius.
    let tolerance_mm = project.flatten_tolerance_mm;
    let band = dc_geometry::rounded_band(&design, 6.0, 0.0, tolerance_mm);
    let outlines: Vec<Vec<Polyline>> =
        dc_geometry::floor_regions(&band, 1.0 + 3.175 / 2.0, tolerance_mm)
            .iter()
            .map(|r| vec![r.outer().polyline().clone()])
            .collect();
    // #710: the copy holds the request's tabs as placed tabs.
    let (copy, profile, _) = dc_cam::inlay::cut_out_profile(
        &project,
        &op,
        op.cut_out.as_ref().expect("a cut-out"),
        &outlines,
        12.0,
    )
    .expect("the tabs are placed");
    let tab = copy
        .tabs
        .iter()
        .filter(|t| profile.targets.contains(&t.instance))
        .find(|t| t.y_mm < 20.0 && t.x_mm > 46.0)
        .expect("a tab under the rectangle");
    let plunge = |x: f64, z: f64| program_at(x, tab.y_mm, &format!("G1 Z{z} F300\n"));
    assert_off(
        check_run(&plunge(tab.x_mm, -11.0), &project, &op, &label, "t3"),
        6,
    );
    check_run(&plunge(tab.x_mm, -10.0), &project, &op, &label, "t3").unwrap();
    let beside = if tab.x_mm > 61.0 {
        tab.x_mm - 8.0
    } else {
        tab.x_mm + 8.0
    };
    check_run(&plunge(beside, -11.0), &project, &op, &label, "t3").unwrap();
}

/// A clipped cut-out leaves its tabs on its open pieces too. The star
/// near three edges is cut out in three open paths from the board's edge
/// to the board's edge (#495), which take its four tabs between them
/// (#710). A plunge on a piece at a tab's centre below the tab's top
/// (2 mm above the board's bottom, Z −10) fails S9; one that stops on
/// its top passes, and so does one through the board 6 mm along the
/// piece from the tab, clear of its span (half its 4 mm width and the
/// bit's 0.75 mm radius). S9 built a tab's spine on a closed outline
/// only, so every plunge on an open piece passed.
#[test]
fn cut_out_plunge_into_a_tab_on_an_open_piece_fails() {
    let mut project = star_near_three_edges();
    let op = near_male(true);
    project.operations = vec![Operation::Inlay(op.clone())];
    let label = RunLabel::CutOut(ToolId::new("t7"));
    let tool = project
        .tools
        .iter()
        .find(|t| t.id.as_str() == "t7")
        .cloned()
        .expect("the end mill");
    let held = material::cut_out_placed(&project, &op, &tool, Board::Male).expect("the cut-out");
    let Some(Operation::Profile(profile)) = held.operations.first() else {
        panic!("the cut-out is held as a Profile");
    };
    let instance = profile.targets.first().expect("its paths' instance");
    let definition = &held
        .instances
        .iter()
        .find(|i| &i.id == instance)
        .expect("the instance")
        .definition;
    let pieces = &held.definitions[definition].profiles;
    assert_eq!(pieces.len(), 3);
    assert!(pieces.iter().all(|p| !p.is_closed()));
    let tabs: Vec<_> = held
        .tabs
        .iter()
        .filter(|t| &t.instance == instance)
        .collect();
    assert_eq!(tabs.len(), 4);

    let operation = Operation::Inlay(op.clone());
    let spines = material::run_tab_spines(&project, &operation, &label, &tool, Board::Male)
        .expect("the tabs resolve");
    assert_eq!(spines.len(), 4, "a spine for each tab, on its open piece");

    let plunge = |at: Point, z: f64| program_at(at.x, at.y, &format!("G1 Z{z} F300\n"));
    for tab in &tabs {
        let centre = Point::new(tab.x_mm, tab.y_mm);
        assert_off(
            check_run(&plunge(centre, -11.0), &project, &op, &label, "t7"),
            6,
        );
        check_run(&plunge(centre, -10.0), &project, &op, &label, "t7").unwrap();
        // Along the piece, clear of this tab's span and of every other's.
        let piece = &pieces[tab.profile];
        let along_mm = |p: Point| {
            dc_geometry::nearest_point(piece, p)
                .expect("on it")
                .along_mm
        };
        let others: Vec<f64> = tabs
            .iter()
            .filter(|t| t.profile == tab.profile)
            .map(|t| along_mm(Point::new(t.x_mm, t.y_mm)))
            .collect();
        let beside = [6.0, -6.0]
            .into_iter()
            .map(|step| along_mm(centre) + step)
            .find(|at| {
                (4.0..=piece.length_mm() - 4.0).contains(at)
                    && others.iter().all(|other| (other - at).abs() > 4.0)
            })
            .expect("room beside the tab");
        let (beside, _) = piece.point_at(beside).expect("a point of the piece");
        check_run(&plunge(beside, -12.2), &project, &op, &label, "t7").unwrap();
    }
}

/// #711: a cut-out whose tab request cannot be placed (a width below 0,
/// which the generator refuses) was held as a cut-out with no tab. Its
/// tabs do not resolve, so the run has no material: a plunge on its path
/// that passes with the request as drawn is off the material.
#[test]
fn cut_out_placed_fails_closed_on_a_request_that_cannot_be_placed() {
    let project = two_shapes();
    let label = RunLabel::CutOut(ToolId::new("t3"));
    let tool = project
        .tools
        .iter()
        .find(|t| t.id.as_str() == "t3")
        .cloned()
        .expect("the end mill");
    let with = |tabs: dc_project::TabSpec| {
        let op = InlayOp {
            cut_out: Some(cut_out(Some(tabs))),
            ..inlay(Board::Male, "t2", 1.0, 6.0)
        };
        let mut project = project.clone();
        project.operations = vec![Operation::Inlay(op.clone())];
        (project, op)
    };
    // On the cut-out's path below the mirrored rectangle (#461), to 2 mm
    // below the stock top: above every tab's top.
    let plunge = program_at(55.0, 16.5875, "G1 Z-2 F300\n");

    let (placed, op) = with(four_tabs());
    assert!(material::cut_out_placed(&placed, &op, &tool, Board::Male).is_some());
    check_run(&plunge, &placed, &op, &label, "t3").unwrap();

    let (unplaced, op) = with(dc_project::TabSpec {
        width_mm: -1.0,
        ..four_tabs()
    });
    assert!(material::cut_out_placed(&unplaced, &op, &tool, Board::Male).is_none());
    let (held, tabs) = Material::held_run(
        &unplaced,
        &Operation::Inlay(op.clone()),
        &label,
        &tool,
        Board::Male,
    );
    assert!(matches!(held, Material::Unresolved), "{held:?}");
    assert!(tabs.is_empty());
    assert_off(check_run(&plunge, &unplaced, &op, &label, "t3"), 6);
}

/// #443: a cut-out's S1 floor is its own through-cut allowance, not the
/// Inlay's: 0.2 mm below the stock bottom passes, 0.3 mm fails.
#[test]
fn cut_out_is_held_to_its_own_allowance() {
    let project = two_shapes();
    let op = InlayOp {
        cut_out: Some(cut_out(Some(four_tabs()))),
        ..inlay(Board::Male, "t2", 1.0, 6.0)
    };
    let mut programs = export_inlay(&project, &op).expect("the male exports");
    let cut_out = programs.pop().expect("a cut-out program");
    assert!(cut_out.contains("Z-12.200"), "{cut_out}");
    assert!(!cut_out.contains("Z-12.201"), "{cut_out}");
}

/// #443, #461: every generated cut-out passes the whole safety pass, S1
/// to S19 with S9's floor ring, path and tab rules: the small star's male with the
/// 60° bit and a 6 mm margin, with and without tabs and a clearing pass,
/// and the two shapes' male, whose mirror moves them, with the 90° bit.
/// The cut-out is the last program, with its own tool.
#[test]
fn generated_cut_outs_pass() {
    let star = small_star();
    let pass = ClearingPass {
        tool: ToolId::new("t3"),
        strategy: ClearanceStrategy::Offset,
        direction: CutDirection::Climb,
        entry: Entry::Plunge,
    };
    for clearing in [Vec::new(), vec![pass.clone()]] {
        for tabs in [None, Some(four_tabs())] {
            let op = InlayOp {
                clearing: clearing.clone(),
                cut_out: Some(cut_out(tabs.clone())),
                ..inlay(Board::Male, "t5", 1.0, 6.0)
            };
            let programs =
                export_inlay(&star, &op).unwrap_or_else(|e| panic!("{clearing:?} {tabs:?}: {e}"));
            assert_eq!(programs.len(), 2 + clearing.len());
            let last = programs.last().expect("a cut-out program");
            assert!(last.contains("cut-out t3"), "{last}");
            assert!(last.contains("Z-12.200"), "{last}");
        }
    }
    let male = InlayOp {
        cut_out: Some(cut_out(Some(four_tabs()))),
        ..inlay(Board::Male, "t2", 1.0, 6.0)
    };
    export_inlay(&two_shapes(), &male).unwrap_or_else(|e| panic!("two shapes: {e}"));
    // #448, #461: open, rounded band edges, the cut-out its radius inside
    // them.
    for (project, rounding_mm) in [(star, 4.0), (two_shapes(), 20.0)] {
        let tool = if rounding_mm < 10.0 { "t5" } else { "t2" };
        let op = InlayOp {
            clearing: vec![pass.clone()],
            outline_rounding_mm: Some(rounding_mm),
            cut_out: Some(cut_out(Some(four_tabs()))),
            ..inlay(Board::Male, tool, 1.0, 6.0)
        };
        let programs =
            export_inlay(&project, &op).unwrap_or_else(|e| panic!("R {rounding_mm}: {e}"));
        assert_eq!(programs.len(), 3);
    }
}

// #495: a male band that runs past the board's edge is clipped to it.

/// A 30 × 10 mm rectangle 2 mm from the right edge of `width_mm` × 50 mm
/// stock (X 28 to 58, Y 20 to 30; a rectangle mirrors onto itself), with
/// small bits, as the stock-boundary rule holds a V-bit to its full
/// radius: `t6` a 60° V-bit 3.175 mm across, `t7` a 1.5 mm end mill.
fn near_edge(width_mm: f64) -> Project {
    with_small_bits(drawn(
        vec![Polyline::rect(Point::new(28.0, 20.0), 30.0, 10.0)],
        width_mm,
        50.0,
    ))
}

/// `p` with the small bits: `t6` a 60° V-bit 3.175 mm across, `t7` a
/// 1.5 mm end mill.
fn with_small_bits(mut p: Project) -> Project {
    p.tools.push(Tool {
        id: ToolId::new("t6"),
        name: "60° V-bit, 3.175 mm".into(),
        cutter: ToolKind::VBit {
            included_angle_deg: 60.0,
        },
        diameter_mm: 3.175,
        ..tool_v_bit_90()
    });
    p.tools.push(Tool {
        id: ToolId::new("t7"),
        name: "1.5 mm end mill".into(),
        diameter_mm: 1.5,
        step_down_mm: Some(1.0),
        ..tool_6_35_upcut()
    });
    p
}

/// The rectangle's male with `t6`: `plug_depth_mm` 0.6 (its floor 2.1 mm
/// below the stock top), margin 8, `t7`'s clearing pass, and with
/// `cut_out` a cut-out by `t7` with four tabs. Its band runs 6 mm past the
/// right edge of 60 mm stock.
fn near_male(cut_out: bool) -> InlayOp {
    InlayOp {
        clearing: vec![ClearingPass {
            tool: ToolId::new("t7"),
            ..edge_pass()
        }],
        cut_out: cut_out.then(|| dc_project::InlayCutOut {
            tool: ToolId::new("t7"),
            tabs: Some(four_tabs()),
            through_cut_allowance_mm: 0.2,
        }),
        ..inlay(Board::Male, "t6", 0.6, 8.0)
    }
}

/// #495: the clipped band comes from the project's stock, never the
/// generator. On 60 mm stock the rectangle's male, with and without a
/// cut-out, passes the whole safety pass. A V-bit plunge to the floor 1
/// mm from the right edge (X 59) keeps its cone in the surround at the
/// start plane, but at the stock top it reaches 1.212 mm out, past the
/// board, where the clipped band ends: S17 refuses it. The end mill's
/// centre 0.5 mm from the edge reaches past the clipped floor: S9 refuses
/// it. On 100 mm stock the band is not clipped, and both pass.
#[test]
fn clipped_band_is_derived_from_the_project() {
    for cut_out in [false, true] {
        export_inlay(&near_edge(60.0), &near_male(cut_out))
            .unwrap_or_else(|e| panic!("cut-out {cut_out}: {e}"));
    }
    let op = near_male(false);
    let v_bit = program_at(59.0, 24.0, "G1 Z-2.1 F300\nY26 F1000\n");
    let end_mill = program_at(59.5, 24.0, "G1 Z-2.1 F300\nY26 F1000\n");
    let clearing = RunLabel::Clearing(ToolId::new("t7"));
    assert_cone_off(check_male(&v_bit, &near_edge(60.0), &op), 6);
    assert_off(
        check_run(&end_mill, &near_edge(60.0), &op, &clearing, "t7"),
        6,
    );
    check_male(&v_bit, &near_edge(100.0), &op).unwrap();
    check_run(&end_mill, &near_edge(100.0), &op, &clearing, "t7").unwrap();
}

/// #495: clipping never loosens the stock-boundary rule. The cut-out
/// generated on 100 mm stock, a closed path round the band 7.25 mm out
/// from the rectangle (X 65.25 on the right), written for the same male
/// on 60 mm stock, cuts off the stock: S7 refuses it. And on 60 mm stock
/// the cut-out's path is open where the board's edge frees the plug: a
/// cut along the board's edge the end mill's radius inside it (X 59.25),
/// where the closed path was dropped, is on the stock but off the path,
/// and S9 refuses it.
#[test]
fn cut_out_off_the_stock_still_fails() {
    let op = near_male(true);
    let mut wide = near_edge(100.0);
    wide.operations = vec![Operation::Inlay(op.clone())];
    let (runs, _) = dc_cam::generate_inlay(&wide, &op).expect("the wide male generates");
    let mut narrow = near_edge(60.0);
    narrow.operations = vec![Operation::Inlay(op.clone())];
    let ops: Vec<EmitOp> = runs
        .into_iter()
        .filter(|run| matches!(run.label, RunLabel::CutOut(_)))
        .map(|run| EmitOp {
            op: Operation::Inlay(op.clone()),
            tool: narrow
                .tools
                .iter()
                .find(|t| t.id == run.tool)
                .cloned()
                .expect("the run's tool"),
            toolpath: run.toolpath,
            holes: None,
            label: run.label,
            board: run.board,
            face: dc_project::Face::Top,
        })
        .collect();
    assert_eq!(ops.len(), 1, "a cut-out run");
    let result = emit_programs(&narrow, &ops, ProgramSplit::ProgramPerTool, DATE);
    assert!(
        matches!(result, Err(ExportError::OffStock { .. })),
        "expected OffStock: {:?}",
        result.err()
    );
    let label = RunLabel::CutOut(ToolId::new("t7"));
    let along_the_edge = program_at(59.25, 22.0, "G1 Z-12.2 F300\nY28 F1000\n");
    assert_off(check_run(&along_the_edge, &narrow, &op, &label, "t7"), 6);
}

/// The inlay test part's star, 60 mm tip to tip, centred at (32, 32) on
/// 100 × 64 mm stock with the small bits ([`with_small_bits`]): its left,
/// bottom and top tips are 2 mm from the board's edges, so [`near_male`]'s
/// 8 mm band is clipped at all three and its cut-out is three open paths.
fn star_near_three_edges() -> Project {
    let inner = 12.0 * std::f64::consts::FRAC_1_SQRT_2;
    let points = [
        (30.0, 0.0),
        (inner, inner),
        (0.0, 30.0),
        (-inner, inner),
        (-30.0, 0.0),
        (-inner, -inner),
        (0.0, -30.0),
        (inner, -inner),
    ];
    let star = Polyline::new(
        points
            .iter()
            .map(|&(x, y)| Vertex::line(x + 32.0, y + 32.0))
            .collect(),
        true,
    );
    with_small_bits(drawn(
        vec![star, Polyline::circle(Point::new(32.0, 32.0), 6.0)],
        100.0,
        64.0,
    ))
}

/// Where `program` rises from `from_z` straight to `to_z` (machine Z as
/// written, three decimals), in XY as written, which with the stock-top
/// origin is the project's: on a cut-out's last pass, once for each rect
/// tab it lifts over, where the tab's stretch starts.
fn rises(program: &str, from_z: &str, to_z: &str) -> Vec<Point> {
    let mut z_at: Option<&str> = None;
    let mut at = Point::new(0.0, 0.0);
    let mut places = Vec::new();
    for line in program.lines() {
        for word in line.split_whitespace() {
            if let Some(x) = word.strip_prefix('X').and_then(|v| v.parse().ok()) {
                at.x = x;
            } else if let Some(y) = word.strip_prefix('Y').and_then(|v| v.parse().ok()) {
                at.y = y;
            } else if let Some(z) = word.strip_prefix('Z') {
                if z_at == Some(from_z) && z == to_z {
                    places.push(at);
                }
                z_at = Some(z);
            }
        }
    }
    places
}

/// #710: a clipped cut-out's tabs are counted for the cut-out, not for
/// each piece the board's edge leaves of it. The star near three edges
/// exports through the whole safety pass, and on its last pass, at Z
/// −12.2, the cut-out rises to the tabs' top (2 mm above the board's
/// bottom, Z −10) four times, once for each tab its request asks for
/// (before, once for each of the four asked of every piece that could
/// hold them). The safety pass places the same four on the paths it
/// derives itself.
#[test]
fn clipped_cut_out_with_tabs_passes_safety() {
    let project = star_near_three_edges();
    let op = near_male(true);
    let programs = export_inlay(&project, &op).expect("the clipped male exports");
    let cut_out = programs.last().expect("a cut-out program");
    assert!(cut_out.contains("cut-out t7"), "{cut_out}");
    let rises = rises(cut_out, "-12.200", "-10.000");
    assert_eq!(rises.len(), 4, "{rises:?}\n{cut_out}");

    let mut with_op = project.clone();
    with_op.operations = vec![Operation::Inlay(op.clone())];
    let tool = with_op
        .tools
        .iter()
        .find(|t| t.id.as_str() == "t7")
        .expect("the end mill");
    let held = material::cut_out_placed(&with_op, &op, tool, Board::Male).expect("the cut-out");
    let Some(Operation::Profile(profile)) = held.operations.first() else {
        panic!("the cut-out is held as a Profile");
    };
    assert_eq!(profile.tabs, None, "the request is placed, not carried");
    let tabs: Vec<Point> = held
        .tabs
        .iter()
        .filter(|t| profile.targets.contains(&t.instance))
        .map(|t| Point::new(t.x_mm, t.y_mm))
        .collect();
    assert_eq!(tabs.len(), 4, "{tabs:?}");
    // Each tab the safety pass places is one the program rises over: the
    // rise is where its stretch starts, half the tab's width (4 mm) and
    // the bit's radius (0.75 mm) from its centre along the path.
    for tab in &tabs {
        assert!(
            rises.iter().any(|p| p.distance_to(*tab) <= 2.75 + 0.01),
            "the program does not rise over the tab at {tab:?}: {rises:?}"
        );
    }
}

// #479: an Inlay's parts closer than the merge distance are one shape.

/// Two 10 mm squares `gap_mm` apart, side by side: X 10 to 20 and 20 +
/// `gap_mm` to 30 + `gap_mm`, Y 20 to 30.
fn near_squares(gap_mm: f64) -> Project {
    drawn(
        vec![
            Polyline::rect(Point::new(10.0, 20.0), 10.0, 10.0),
            Polyline::rect(Point::new(20.0 + gap_mm, 20.0), 10.0, 10.0),
        ],
        60.0,
        60.0,
    )
}

/// #479: the safety pass merges an Inlay's near parts as the generator
/// does, from the project. On the female of two squares 0.001 mm apart, a
/// cut 1 mm deep along the edge of the first, whose cone is 1 mm across
/// at the stock top, runs over the gap into the second: in the merged
/// design. With the squares 0.1 mm apart the wall between them stands to
/// the stock top, and the same cut is off the material.
#[test]
fn female_holds_merged_parts_as_one_shape() {
    let op = inlay(Board::Female, "t2", 1.0, 3.0);
    let cut = program_at(20.0, 25.0, "G1 Z-1 F300\nY26 F1000\n");
    check_male(&cut, &near_squares(0.001), &op).unwrap();
    assert_cone_off(check_male(&cut, &near_squares(0.1), &op), 6);
}

/// #479: the female and male of two squares 0.001 mm apart, and of a
/// 3 mm circle 0.005 mm from a 10 mm square, generated, pass the whole
/// safety pass with the 90° bit, with and without a clearing pass.
#[test]
fn generated_near_parts_pass_the_safety_pass() {
    let pinch = drawn(
        vec![
            Polyline::circle(Point::new(17.0, 25.0), 3.0),
            Polyline::rect(Point::new(20.005, 20.0), 10.0, 10.0),
        ],
        60.0,
        60.0,
    );
    let pass = ClearingPass {
        tool: ToolId::new("t3"),
        strategy: ClearanceStrategy::Offset,
        direction: CutDirection::Climb,
        entry: Entry::Plunge,
    };
    for project in [near_squares(0.001), pinch] {
        for side in [Board::Female, Board::Male] {
            for clearing in [Vec::new(), vec![pass.clone()]] {
                let op = InlayOp {
                    clearing: clearing.clone(),
                    ..inlay(side, "t2", 1.0, 6.0)
                };
                export_inlay(&project, &op)
                    .unwrap_or_else(|e| panic!("{side:?} {clearing:?}: {e}"));
            }
        }
    }
}
