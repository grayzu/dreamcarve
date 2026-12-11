// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Golden parity: DreamCarve's output against PureCutCNC's, captured into
//! `tests/golden/<case>/` by `tools/parity/`
//! (`docs/specs/phase-1/functional.md`, acceptance test 14;
//! `docs/specs/phase-2/functional.md`, acceptance test 38;
//! `docs/specs/phase-2/design.md`, "Test plan → dc-gcode").
//!
//! Each test has the DreamCarve project equivalent to the case's
//! PureCutCNC project (`tools/parity/cases/<case>.camj`): the phase 1
//! Profile cases build it here, and the phase 2 cases load it from
//! `tests/golden/<case>/dreamcarve.dcv`. PureCutCNC is Y-down with its
//! origin at the stock's top-left corner (Y-down) and Z zero at the stock
//! top; DreamCarve is Y-up (ADR-0001), so every DreamCarve Y is the stock
//! height minus the PureCutCNC Y, and the origin is the bottom-left corner,
//! Z zero at the stock top. Both programs then share one machine frame and
//! are compared in it. What the harness checks is in [`harness::check`];
//! each case's README lists the differences.
//!
//! The Photo V-Carve cases (`photo-raster-*`, #647) are RasterCarve's
//! programs instead, captured by `tools/parity/photo/capture.py` and
//! compared groove for groove by [`photo::check`].
//!
//! Every phase 2 case uses 150 × 100 × 12 mm stock and a 6.35 mm end mill
//! at feed 1500, plunge 500 and 18000 RPM unless its comment says
//! otherwise, with climb milling and safe Z 5 mm above the stock top.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

#[path = "golden/harness.rs"]
mod harness;
#[path = "golden/photo.rs"]
mod photo;

use dc_project::Depth;
use std::f64::consts::FRAC_PI_4;

use dc_geometry::{Point, Polyline, Transform};
use dc_project::test_support::sample_project;
use dc_project::{
    CutDirection, DefinitionId, FeatureDefinition, FeatureInstance, InstanceId, MachineOrigin,
    Operation, OriginXy, OriginZ, Project, Side, Stock, TabPlacement, TabShape, TabSpec,
};
use harness::{Case, Difference, Order};

/// Stock thickness of every case, mm (PureCutCNC `stock.thickness`).
const THICKNESS_MM: f64 = 12.0;

/// One shape of a case: a definition-space outline and where it is placed.
struct Shape {
    outline: Polyline,
    placement: Transform,
}

/// A rectangle `width_mm` × `height_mm` with its lower-left corner at
/// (`x_mm`, `y_mm`), Y-up.
fn rect(x_mm: f64, y_mm: f64, width_mm: f64, height_mm: f64) -> Shape {
    Shape {
        outline: Polyline::rect(Point::new(0.0, 0.0), width_mm, height_mm),
        placement: Transform::translate(x_mm, y_mm),
    }
}

/// A circle of `diameter_mm` centred at (`x_mm`, `y_mm`), Y-up, whose
/// outline starts `start_rad` counter-clockwise from +X.
fn circle(x_mm: f64, y_mm: f64, diameter_mm: f64, start_rad: f64) -> Shape {
    Shape {
        outline: Polyline::circle(Point::new(0.0, 0.0), diameter_mm / 2.0),
        placement: Transform::rotate(start_rad).then(Transform::translate(x_mm, y_mm)),
    }
}

/// The settings every case shares with its `.camj`: a 6.35 mm tool at feed
/// 1500, plunge 500, 18000 RPM; 4 mm per pass; climb; safe Z 5 mm above the
/// stock top; origin at the stock's bottom-left corner (PureCutCNC's
/// top-left, Y-down), Z zero at the stock top; the grblHAL post-processor.
fn project(
    name: &str,
    width_mm: f64,
    height_mm: f64,
    shapes: Vec<Shape>,
    side: Side,
    depth_mm: f64,
    tabs: Option<TabSpec>,
) -> Project {
    let mut project = sample_project();
    project.name = name.into();
    project.stock = Stock {
        width_mm,
        height_mm,
        thickness_mm: Some(THICKNESS_MM),
        sides: dc_project::Sides::One,
    };
    project.origin = MachineOrigin {
        xy: OriginXy::BottomLeft,
        z: OriginZ::StockTop,
    };
    project.post_processor =
        dc_project::PostProcessorRef::latest("grblhal").expect("grblHAL is bundled");
    let tool = &mut project.tools[0];
    tool.feed_mm_min = Some(1500.0);
    tool.plunge_mm_min = Some(500.0);
    tool.rpm = Some(18000);

    project.definitions.clear();
    project.instances.clear();
    let mut targets = Vec::new();
    for (index, shape) in shapes.into_iter().enumerate() {
        let definition = DefinitionId::new(format!("d{}", index + 1));
        let instance = InstanceId::new(format!("i{}", index + 1));
        project.definitions.insert(
            definition.clone(),
            FeatureDefinition {
                id: definition.clone(),
                name: format!("Shape {}", index + 1),
                shape: None,
                profiles: vec![shape.outline],
                model: None,
            },
        );
        project.instances.push(FeatureInstance {
            id: instance.clone(),
            definition,
            transform: shape.placement,
            name: format!("Shape {}", index + 1),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(THICKNESS_MM),
            z_bottom_mm: Some(0.0),
        });
        targets.push(instance);
    }

    let Some(Operation::Profile(op)) = project.operations.first_mut() else {
        panic!("sample project has a profile operation");
    };
    op.targets = targets;
    op.side = side;
    op.depth = Some(Depth::Mm(depth_mm));
    op.step_down_mm = Some(4.0);
    op.direction = CutDirection::Climb;
    op.through_cut_allowance_mm = 0.0;
    op.safe_z_mm = 5.0;
    op.tabs = tabs;
    project
}

/// Outside profile of a 100 × 50 mm rectangle (functional acceptance test
/// 8's size), through 12 mm stock in three 4 mm passes. The rectangle sits
/// off-centre in the 150 × 100 mm stock, at (20, 30) Y-up, which is (20, 20)
/// Y-down in the `.camj`, so a lost Y flip moves every point.
#[test]
fn profile_outside_rect() {
    harness::check(&Case {
        name: "profile-outside-rect",
        project: project(
            "profile-outside-rect",
            150.0,
            100.0,
            vec![rect(20.0, 30.0, 100.0, 50.0)],
            Side::Outside,
            12.0,
            None,
        ),
        differences: vec![],
        order: Order::Sets,
    });
}

/// Inside profile of a 60 mm circle centred at (70, 55) Y-up, 10 mm deep:
/// passes at Z 8, 4 and 2 above the stock bottom, the last one shallower
/// (functional acceptance test 4). PureCutCNC cuts the inside of a
/// `subtract` feature whose `z_bottom` is 2.
#[test]
fn profile_inside_circle() {
    harness::check(&Case {
        name: "profile-inside-circle",
        project: project(
            "profile-inside-circle",
            150.0,
            100.0,
            vec![circle(70.0, 55.0, 60.0, 0.0)],
            Side::Inside,
            10.0,
            None,
        ),
        differences: vec![],
        order: Order::Sets,
    });
}

/// A 60 mm circle containing a 30 mm circle, outside profile (functional
/// acceptance test 10): DreamCarve nests the inner circle as a hole and
/// cuts it on the inside, then the outer circle on the outside, in one
/// operation. PureCutCNC needs two operations for the same cuts, an inside
/// route on a `subtract` circle and then an outside route on an `add`
/// circle. The harness compares each Z level as a set of moves, so the
/// order of the two contours does not matter.
#[test]
fn profile_ring() {
    harness::check(&Case {
        name: "profile-ring",
        project: project(
            "profile-ring",
            150.0,
            100.0,
            vec![circle(75.0, 50.0, 60.0, 0.0), circle(75.0, 50.0, 30.0, 0.0)],
            Side::Outside,
            12.0,
            None,
        ),
        differences: vec![],
        order: Order::Sets,
    });
}

/// The coaster (functional spec, "Test part"): outside profile of a 90 mm
/// circle with four rect tabs 8 mm wide and 3 mm tall (acceptance test 11).
///
/// Intentional differences, also in `tests/golden/profile-tabs-circle/README.md`:
///
/// - **Tabs are placed along the path.** DreamCarve raises
///   `width + diameter` = 14.35 mm of tool-centre path per tab. PureCutCNC
///   raises the part of the path inside a world rectangle grown by the tool
///   radius, which on this curve is 0.054 mm longer. The `.camj` tabs are
///   7.947 mm wide so that PureCutCNC's raised span on this 48.175 mm
///   radius path is also 14.35 mm long, and they sit where DreamCarve's
///   `Count(4)` puts its tabs: the circle is placed rotated 45°, so its
///   path starts on a diagonal and the tab centres, an eighth of the path
///   from the start and a quarter apart, fall on the axes.
///
/// The `.camj` outline is a 360-sided polygon on the circle rather than a
/// PureCutCNC `circle`, which is sampled every 10°: where tabs split that
/// coarser path, the split points sit up to 0.034 mm inside the circle.
/// - **Rect tab steps run at the plunge rate.** DreamCarve lifts onto and
///   drops off a rect tab with vertical moves at the plunge rate
///   (`docs/specs/phase-1/design.md`, "Profile contour", step 7; a straight
///   plunge must carry the plunge rate, functional acceptance test 7).
///   PureCutCNC makes both steps at the cutting feed.
#[test]
fn profile_tabs_circle() {
    harness::check(&Case {
        name: "profile-tabs-circle",
        project: project(
            "profile-tabs-circle",
            120.0,
            120.0,
            vec![circle(60.0, 60.0, 90.0, FRAC_PI_4)],
            Side::Outside,
            12.0,
            Some(TabSpec {
                placement: TabPlacement::Count { count: 4 },
                width_mm: 8.0,
                height_mm: 3.0,
                shape: TabShape::Rect,
                on_holes: false,
                avoid_corners: false,
            }),
        ),
        differences: vec![Difference::RectTabStepsAtPlungeRate],
        order: Order::Sets,
    });
}

/// A phase 2 case: its DreamCarve project is
/// `tests/golden/<name>/dreamcarve.dcv`.
fn case(name: &'static str, differences: Vec<Difference>, order: Order) -> Case {
    Case {
        name,
        project: harness::load(name),
        differences,
        order,
    }
}

/// Offset Pocket of a 60 × 40 mm rectangle at (30, 30) Y-up ((30, 30)
/// Y-down too: the stock is 100 high and the pocket centred), 6 mm deep in
/// 3 mm passes at step-over 0.4. The rings are compared per level as sets;
/// the diagonal ring-to-ring links, which move with the rings' start
/// corner, by their lengths. PureCutCNC's `roundOutsideCorners` is off: it
/// would round the inner rings' corners, which DreamCarve keeps sharp.
#[test]
fn pocket_offset_rect() {
    harness::check(&case("pocket-offset-rect", vec![], Order::Sets));
}

/// Offset Pocket of an 80 × 60 mm rectangle at (20, 20) round a 20 mm
/// circular island at (60, 50), 6 mm deep in 3 mm passes. The `.camj`
/// island is a 360-sided polygon on the circle, because PureCutCNC samples
/// a `circle` too coarsely for 0.01 mm; DreamCarve's is a true circle.
#[test]
fn pocket_offset_island() {
    harness::check(&case("pocket-offset-island", vec![], Order::Sets));
}

/// Raster Pocket of the `pocket-offset-rect` rectangle at 0°, wall pass
/// first as PureCutCNC cuts it. The lines are compared without direction
/// and the links between them not at all ([`Difference::RasterLineOrder`]).
#[test]
fn pocket_raster_0deg() {
    harness::check(&case(
        "pocket-raster-0deg",
        vec![Difference::RasterLineOrder],
        Order::Sets,
    ));
}

/// As `pocket_raster_0deg` at 45°: lines along (1, 1). PureCutCNC rotates
/// by −`pocketAngle` in its Y-down frame, so its +45° is DreamCarve's 135°
/// (#146); the `.camj` says `pocketAngle: -45`.
#[test]
fn pocket_raster_45deg() {
    harness::check(&case(
        "pocket-raster-45deg",
        vec![Difference::RasterLineOrder],
        Order::Sets,
    ));
}

/// The rectangle roughed with the 6.35 mm tool leaving 0.5 mm, then
/// cleared with a 3.175 mm tool (feed 1200, plunge 400) in one program with
/// an `M6`. DreamCarve's second Pocket is `rest_of` the first; PureCutCNC's
/// is a finish pass on the rough's `stockToLeaveRadial`
/// ([`Difference::RestMachiningAgainstFinishPass`]).
#[test]
fn pocket_rough_then_rest() {
    harness::check(&case(
        "pocket-rough-then-rest",
        vec![Difference::RestMachiningAgainstFinishPass],
        Order::Sets,
    ));
}

/// Four 6 mm circles drilled 8 mm deep with a 5 mm drill (feed 1500,
/// plunge 300, 12000 RPM), retract 1 mm. They are drawn at (20, 50),
/// (95, 65), (130, 45) and (55, 30) Y-up and drilled nearest-first from the
/// first: (20, 50), (55, 30), (95, 65), (130, 45). PureCutCNC's walk starts
/// elsewhere but gives the same order here. Holes are compared in order.
#[test]
fn drill_simple() {
    harness::check(&case("drill-simple", vec![], Order::Sets));
}

/// The same holes 12 mm deep in 4 mm pecks with full retracts: DreamCarve
/// pecks to Z −3, −7, −11 and −12 from its retract plane at 1, PureCutCNC to
/// −4, −8 and −12 from the stock top ([`Difference::PecksFromRetractPlane`],
/// #153).
#[test]
fn drill_peck() {
    harness::check(&case(
        "drill-peck",
        vec![Difference::PecksFromRetractPlane],
        Order::Sets,
    ));
}

/// Engrave, 3 mm deep in 1.5 mm passes: an open zigzag through (20, 20),
/// (50, 40), (80, 20) and (110, 40), and a closed rectangle drawn from
/// (30, 80) clockwise in the machine frame, the way the `.camj` draws it
/// (Engrave follows the drawing).
#[test]
fn engrave_open_closed() {
    harness::check(&case("engrave-open-closed", vec![], Order::Sets));
}

/// Outside Profile of a 100 × 50 mm rectangle at (25, 25), 12 mm deep in
/// 4 mm passes, with a 15° ramp. DreamCarve's ramp starts at the lap's
/// entry point and later passes ramp down from the previous one; PureCutCNC
/// centres its zigzag elsewhere and ramps from safe Z every pass
/// ([`Difference::EntryPlacement`], #165, #174).
#[test]
fn profile_ramp() {
    harness::check(&case(
        "profile-ramp",
        vec![Difference::EntryPlacement],
        Order::Sets,
    ));
}

/// Inside Profile of a 40 mm circle at (75, 50), 12 mm deep in 4 mm
/// passes, entered by a helix half the tool's diameter at 10°. Both
/// programs helix down counter-clockwise (climb inside) on a 3.175 mm
/// circle; DreamCarve places it at its lap start and later passes rejoin
/// the bore, PureCutCNC places it elsewhere and helixes from safe Z every
/// pass ([`Difference::EntryPlacement`]).
#[test]
fn profile_helix_inside() {
    harness::check(&case(
        "profile-helix-inside",
        vec![Difference::EntryPlacement],
        Order::Sets,
    ));
}

/// Outside Profile of a 100 × 50 mm rectangle at (25, 25), one 4 mm pass,
/// with a 6.35 mm, 90° lead-in and lead-out. PureCutCNC leads only with a
/// ramped entry, so both enter by a 15° ramp. DreamCarve's rectangle is
/// drawn from its top-right corner so that its contour starts where
/// PureCutCNC's does: the lead's arrival ties on the contour's edge order
/// (#185). The lead arcs match; their feed differs by design
/// ([`Difference::LeadArcsAtCuttingFeed`]). One pass, because DreamCarve
/// plans one lead per path and PureCutCNC one per level.
#[test]
fn profile_lead() {
    harness::check(&case(
        "profile-lead",
        vec![
            Difference::EntryPlacement,
            Difference::LeadArcsAtCuttingFeed,
        ],
        Order::Sets,
    ));
}

/// Inside Profile of a 40 × 30 mm rectangle at (55, 35), 6 mm deep in
/// 3 mm passes, with dogbones: four notches along the corner bisectors,
/// cut out and back at the tool's 4 mm step-down levels, Z −4 and −6.
/// DreamCarve cuts each from the Z −6 lap as it passes the corner, rising
/// in the lap's column to Z −4 rather than retracting (#373,
/// [`Difference::NotchRisesFromLapEnd`]).
#[test]
fn profile_dogbone() {
    harness::check(&case(
        "profile-dogbone",
        vec![Difference::NotchRisesFromLapEnd],
        Order::Sets,
    ));
}

/// Three 30 × 30 mm parts at x 10, 60 and 110 (y 35), each with a 12 mm
/// hole at its centre, cut through in 4 mm passes under
/// `full_depth_first` (PureCutCNC `feature_first`). PureCutCNC routes an
/// inside edge only round `subtract` features and an outside edge only
/// round `add` ones, so both projects have two operations: the holes, then
/// the parts. Compared in order: each shape to full depth, nearest first.
#[test]
fn order_full_depth_first() {
    harness::check(&case("order-full-depth-first", vec![], Order::InOrder));
}

/// The `order_full_depth_first` parts under `pass_first` (PureCutCNC
/// `level_first`). The passes are compared in order, each as a set; the
/// order of shapes within a pass differs by design
/// ([`Difference::PassOrderWithinLayer`]).
#[test]
fn order_pass_first() {
    harness::check(&case(
        "order-pass-first",
        vec![Difference::PassOrderWithinLayer],
        Order::InOrder,
    ));
}

/// Medial V-Carve of a 40 × 10 mm rectangle at (20, 20) Y-up ((20, 10)
/// Y-down in the 80 × 40 mm stock), 60° V-bit, clamped at 5 mm
/// (`docs/specs/phase-3/design.md`, "Golden corpus"; functional 49): the
/// corner arms are compared region by region as sets; the 8.66 mm spine,
/// clamped, is upstream's at the flat depth and DreamCarve's floor, which
/// must reach every point of upstream's
/// ([`harness::check`] → `vcarve::compare`).
#[test]
fn vcarve_medial_rect() {
    harness::check(&case(
        "vcarve-medial-rect",
        vec![
            Difference::DescentsHeldToPlunge,
            Difference::ChainsOnTheAxis,
        ],
        Order::InOrder,
    ));
}

/// Medial V-Carve of a 20 × 20 mm square at (15, 12) Y-up, 90° V-bit,
/// clamped at 3 mm: the four diagonals, each rising above the floor at
/// its corner, so DreamCarve keeps them whole.
#[test]
fn vcarve_medial_square() {
    harness::check(&case(
        "vcarve-medial-square",
        vec![
            Difference::DescentsHeldToPlunge,
            Difference::ChainsOnTheAxis,
        ],
        Order::InOrder,
    ));
}

/// Medial V-Carve of `testCircleCollapsesToCenter`'s 64-gon, radius 8 mm,
/// centred at (30, 25) Y-up, 60° V-bit, clamped at 5 mm: upstream plunges
/// once at the centre, which DreamCarve's floor must reach.
#[test]
fn vcarve_medial_circle() {
    harness::check(&case(
        "vcarve-medial-circle",
        vec![Difference::DescentsHeldToPlunge],
        Order::InOrder,
    ));
}

/// Medial V-Carve of a 40 mm square at (20, 10) round a 20 mm square
/// island at (30, 20), 90° V-bit, clamped at 3 mm: the cycle round the
/// island and the outer corner arms. In the `.camj` the island is an
/// `add` feature; in DreamCarve both squares are targets, nested.
#[test]
fn vcarve_medial_ring() {
    harness::check(&case(
        "vcarve-medial-ring",
        vec![
            Difference::DescentsHeldToPlunge,
            Difference::ChainsOnTheAxis,
        ],
        Order::InOrder,
    ));
}

/// Medial V-Carve of `testLShapeJunctionAndReflexCorner`'s L, 60° V-bit,
/// clamped at 5 mm: the junction, and no surface tip at the reflex
/// corner. The L is mirrored by the Y flip, so the twin draws it mirrored.
#[test]
fn vcarve_medial_l() {
    harness::check(&case(
        "vcarve-medial-l",
        vec![
            Difference::DescentsHeldToPlunge,
            Difference::ChainsOnTheAxis,
        ],
        Order::InOrder,
    ));
}

/// Medial V-Carve of the outline text "Rag", 10 mm, the regions of
/// `tests/fixtures/vcarve/rag.json` placed at (10, 25) Y-up, 60° V-bit,
/// clamped at 5 mm (no stroke reaches it). R, a and g are compared in
/// that order. Where upstream's simplified chords take the cone past a
/// wall, DreamCarve's depth fitting raises the carve
/// ([`Difference::ChainDepthFitted`]); where upstream's medial axis
/// leaves a corner or a curved stroke end short, DreamCarve's runs into
/// it (#456, [`Difference::EveryCornerReached`]).
#[test]
fn vcarve_medial_text_rag() {
    harness::check(&case(
        "vcarve-medial-text-rag",
        vec![
            Difference::DescentsHeldToPlunge,
            Difference::ChainDepthFitted,
            Difference::EveryCornerReached,
            Difference::ChainsOnTheAxis,
        ],
        Order::InOrder,
    ));
}

/// Medial V-Carve of `testGeneratorTriangle`'s triangle at (15, 12) Y-up,
/// 60° V-bit: three arms meeting at the incentre, whose 11.1 mm depth is
/// clamped at 5 mm.
#[test]
fn vcarve_medial_triangle() {
    harness::check(&case(
        "vcarve-medial-triangle",
        vec![
            Difference::DescentsHeldToPlunge,
            Difference::ChainsOnTheAxis,
        ],
        Order::InOrder,
    ));
}

/// Offset V-Carve of a 20 × 20 mm square at (15, 12) Y-up, 60° V-bit,
/// step-over 1 mm, climb, clamped at 4 mm: the rings at 1.732 and
/// 3.464 mm, level by level as sets, the same way round. DreamCarve's
/// ring at the flat depth is its floor trace, and the links between
/// levels follow each ring's start (#407); neither is compared.
#[test]
fn vcarve_offset_square() {
    harness::check(&case(
        "vcarve-offset-square",
        vec![Difference::DescentsHeldToPlunge],
        Order::InOrder,
    ));
}

/// Photo V-Carve of `tests/fixtures/photo/ramp.png` (64 × 32, black left
/// to white right) against RasterCarve's defaults at `--width 0.1`
/// (inches): 2.54 × 1.27 mm at (10, 10) on 6 mm stock, a 30° V-bit,
/// `max_depth_mm` 2.032, lines at 22.5° and 1.1 groove widths apart,
/// sampled every 0.254 mm. Two grooves: the one-point groove through the
/// top-left corner, then one across the picture. The golden is scaled by
/// 25.4 ([`photo::check`]; `tests/golden/photo-raster-inch/README.md`).
#[test]
fn photo_raster_inch() {
    photo::check(
        "photo-raster-inch",
        25.4,
        &[photo::Difference::Resampled {
            pixel_mm: 25.4 / 200.0,
        }],
    );
}

/// Photo V-Carve of `tests/fixtures/photo/radial.png` (64 × 64, white
/// centre to black edge) against RasterCarve's `--metric --width 100 -t 30
/// -d 2 -a 22.5 -s 110 -r 0.25`: 100 mm square at (10, 10) on 6 mm stock,
/// `max_depth_mm` 2, sampled every 0.25 mm; 111 grooves
/// ([`photo::check`]; `tests/golden/photo-raster-metric/README.md`).
#[test]
fn photo_raster_metric() {
    photo::check(
        "photo-raster-metric",
        1.0,
        &[photo::Difference::LastLineUncut],
    );
}

/// The RasterCarve cases (phase 3, slice 25, #647), which their own tests
/// compare.
const PHOTO_CASES: [&str; 2] = ["photo-raster-inch", "photo-raster-metric"];

/// The surface cases: Surface Rough's (phase 7, slice 10; acceptance
/// 177) and Surface Finish's with the Parallel strategy (slice 11;
/// acceptance 183). Since slice 12 gave the safety pass a surface
/// operation's material each is written here, through the whole pass
/// ([`surface_cases_are_written`]), and each rough's program is held to
/// PureCutCNC's `program.nc` in what the two programs share exactly:
/// the levels it cuts at ([`surface_rough_cases_cut_at_the_golden_levels`]).
/// Where the rings run is compared at the toolpath, with what is and is
/// not matched, in `crates/dc-cam/tests/surface_golden.rs`; a finish's
/// heights differ from PureCutCNC's within each case's stated bound, so
/// its comparison stays there too.
const SURFACE_CASES: [&str; 6] = [
    "surface-block-rough",
    "surface-model-in-pocket-rough",
    "surface-block-parallel",
    "surface-cone-parallel",
    "surface-cone-waterline",
    "surface-block-waterline",
];

/// True for the two surface operations.
fn is_surface(op: &Operation) -> bool {
    matches!(op, Operation::SurfaceRough(_) | Operation::SurfaceFinish(_))
}

/// The heights, machine Z in mm, highest first, of the cutting moves of
/// `text` that move across at one height below `below`: a program's
/// levels.
fn levels_of(text: &str, below: f64) -> Vec<f64> {
    let mut levels: Vec<f64> = dc_gcode::parse_motion(text)
        .expect("the program parses")
        .iter()
        .filter(|mv| !matches!(mv.kind, dc_gcode::parse::MotionKind::Rapid))
        .filter_map(|mv| {
            let (fx, fy, fz) = (mv.from.x?, mv.from.y?, mv.from.z?);
            let (tx, ty, tz) = (mv.to.x?, mv.to.y?, mv.to.z?);
            ((fz - tz).abs() < 1e-9 && (fx - tx).hypot(fy - ty) > 1e-6 && tz < below).then_some(tz)
        })
        .collect();
    levels.sort_by(|a, b| b.total_cmp(a));
    levels.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    levels
}

/// Acceptance 177 on `program.nc`: each rough case's program, written by
/// DreamCarve through the safety pass, cuts at exactly the levels of
/// PureCutCNC's, to the thousandth of a millimetre both are written to.
/// In the model-in-pocket case the Pocket is in the project for the
/// floor it gives and is not written: PureCutCNC's program holds the
/// rough alone.
#[test]
fn surface_rough_cases_cut_at_the_golden_levels() {
    for (name, below) in [
        ("surface-block-rough", 0.0),
        ("surface-model-in-pocket-rough", 0.0),
    ] {
        let project = harness::load(name);
        let ours = harness::emit_program_with_warnings(name, &project, &is_surface).0;
        let golden = std::fs::read_to_string(harness::golden_dir(name).join("program.nc"))
            .unwrap_or_else(|e| panic!("{name}: program.nc: {e}"));
        let (ours, golden) = (levels_of(&ours, below), levels_of(&golden, below));
        assert!(golden.len() >= 4, "{name}: {} golden levels", golden.len());
        assert_eq!(ours.len(), golden.len(), "{name}: {ours:?} for {golden:?}");
        for (a, b) in ours.iter().zip(&golden) {
            assert!(
                (a - b).abs() <= 0.001 + 1e-9,
                "{name}: {ours:?} for {golden:?}"
            );
        }
    }
}

/// Phase 7, slice 12: every surface case's project is written, a rough
/// and a finish alike, and the program has passed the whole safety
/// pass, S23 to S25 among its rules; no arc is fitted to it.
#[test]
fn surface_cases_are_written() {
    for name in SURFACE_CASES {
        let project = harness::load(name);
        let text = harness::emit_program_with_warnings(name, &project, &is_surface).0;
        let cuts = dc_gcode::parse_motion(&text)
            .expect("the program parses")
            .iter()
            .filter(|mv| !matches!(mv.kind, dc_gcode::parse::MotionKind::Rapid))
            .count();
        assert!(cuts > 100, "{name}: {cuts} cutting moves");
        if name.ends_with("-parallel") || name.ends_with("-waterline") {
            let arcs = dc_gcode::parse_motion(&text)
                .expect("the program parses")
                .iter()
                .filter(|mv| {
                    matches!(
                        mv.kind,
                        dc_gcode::parse::MotionKind::ArcCw | dc_gcode::parse::MotionKind::ArcCcw
                    )
                })
                .count();
            assert_eq!(arcs, 0, "{name}: an arc in a finish");
        }
    }
}

/// The V-Carve cases (phase 3, slice 10, #410), which their own tests
/// compare.
const VCARVE_CASES: [&str; 8] = [
    "vcarve-medial-rect",
    "vcarve-medial-square",
    "vcarve-medial-circle",
    "vcarve-medial-ring",
    "vcarve-medial-l",
    "vcarve-medial-text-rag",
    "vcarve-medial-triangle",
    "vcarve-offset-square",
];

/// Every case this file compares: its directory under `tests/golden/` and
/// its test.
const CASES: [(&str, fn()); 18] = [
    ("profile-outside-rect", profile_outside_rect),
    ("profile-inside-circle", profile_inside_circle),
    ("profile-ring", profile_ring),
    ("profile-tabs-circle", profile_tabs_circle),
    ("pocket-offset-rect", pocket_offset_rect),
    ("pocket-offset-island", pocket_offset_island),
    ("pocket-raster-0deg", pocket_raster_0deg),
    ("pocket-raster-45deg", pocket_raster_45deg),
    ("pocket-rough-then-rest", pocket_rough_then_rest),
    ("drill-simple", drill_simple),
    ("drill-peck", drill_peck),
    ("engrave-open-closed", engrave_open_closed),
    ("profile-ramp", profile_ramp),
    ("profile-helix-inside", profile_helix_inside),
    ("profile-lead", profile_lead),
    ("profile-dogbone", profile_dogbone),
    ("order-full-depth-first", order_full_depth_first),
    ("order-pass-first", order_pass_first),
];

/// Slice 3.1-3 (#403, `docs/specs/phase-3/design.md`, "Data model →
/// dc-cam"): `CutBlock::entry_z_mm` changes no phase 1 or 2 program. Every
/// phase 1 and 2 case in `tests/golden/` is compared here, all 18 of them,
/// except `smoke` (a capture check only, its README says) and the
/// `post-<id>-coaster` cases, which `dreamcarve`'s CLI tests compare byte
/// for byte. The [`VCARVE_CASES`] and [`PHOTO_CASES`] have their own
/// tests, and the [`SURFACE_CASES`] theirs above and in `dc-cam`. A case added
/// without a test fails this.
#[test]
fn phase_1_and_2_cases_are_unchanged() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let on_disk: std::collections::BTreeSet<String> = std::fs::read_dir(&root)
        .expect("tests/golden is readable")
        .map(|entry| entry.expect("a golden directory entry").file_name())
        .filter_map(|name| name.into_string().ok())
        .filter(|name| {
            name != "smoke" && !(name.starts_with("post-") && name.ends_with("-coaster"))
        })
        .collect();
    let compared: std::collections::BTreeSet<String> = CASES
        .iter()
        .map(|(name, _)| *name)
        .chain(VCARVE_CASES)
        .chain(PHOTO_CASES)
        .chain(SURFACE_CASES)
        .map(str::to_owned)
        .collect();
    assert_eq!(compared, on_disk, "every golden case has a test");
    let mut run = 0;
    for (name, check) in CASES {
        check();
        run += 1;
        eprintln!("golden case {name} unchanged");
    }
    assert_eq!(run, 18, "golden cases run");
}
