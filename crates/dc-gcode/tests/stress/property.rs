// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The property (#464): for every design and operation, generation either
//! succeeds, every run passing `assert_run_safe` and every program the
//! whole safety pass (S1–S19), an Inlay pair seating within
//! [`SEAT_MM`]; or it fails with a user-facing error of [`explains`]'s
//! allow-list. Anything else is a failure, reported with the case that
//! found it.

use super::designs::{Design, bounds};
use super::rng::Rng;
use dc_cam::test_support::assert_run_safe;
use dc_cam::test_support::seat::{SEAT_MM, fit};
use dc_cam::{CamError, ToolRun, generate_inlay, generate_vcarve};
use dc_gcode::{EmitOp, ProgramSplit, emit_programs};
use dc_geometry::{Point, Transform};
use dc_project::test_support::{sample_project, tool_6_35_upcut};
use dc_project::{
    Board, ClearanceStrategy, ClearingPass, CutDirection, DefinitionId, Entry, FeatureDefinition,
    FeatureInstance, InlayCutOut, InlayOp, InstanceId, MachiningOrder, MaleBoard, Operation,
    OperationId, Problem, Project, Stock, TabPlacement, TabShape, TabSpec, Tool, ToolId, ToolKind,
    Units, VCarveOp, VCarveStrategy, validate,
};
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

const DATE: &str = "2026-11-01";

/// The bench V-bits' included angles, degrees: all 6.35 mm (1/4 in).
const V_BITS_DEG: [f64; 4] = [15.0, 30.0, 60.0, 90.0];

/// The clearing and cut-out end mill's diameter, mm.
const END_MILL_MM: f64 = 3.175;

/// The operations each design is carved with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Inlay with its male board unset (#498): the female board alone, with
    /// a clearing pass of its own one time in two.
    Female,
    /// Inlay cutting both boards (#498), its male on a male board of its
    /// own thickness, no clearing: the band's edge is a V wall. Each male
    /// case seats its own two boards.
    MaleVWall,
    /// Inlay male with the end mill's clearing pass: an open edge.
    MaleOpenEdge,
    /// Inlay male with `outline_rounding_mm`.
    MaleRounded,
    /// Inlay male with a cut-out.
    MaleCutOut,
    /// Inlay male whose band is a drawn boundary (#604), no clearing: a V
    /// wall at the drawn edge.
    BoundaryVWall,
    /// Inlay male with a drawn boundary and the end mill's pass: an open
    /// edge.
    BoundaryOpenEdge,
    /// Inlay male with a drawn boundary and a cut-out.
    BoundaryCutOut,
    /// V-Carve from the stock top.
    VCarveTop,
    /// V-Carve from a start depth on a floor cleared beforehand.
    VCarveStart,
}

/// Which pairs the seat check simulates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seats {
    /// None.
    None,
    /// One male, by turn: the case's seed picks it.
    One,
    /// Every male.
    All,
}

/// One design ready to carve: its project (no operations) and the
/// operations, each to be generated in a copy of it alone.
pub struct Case {
    /// The family, seed and drawing, to name the case.
    pub label: String,
    /// The family's name.
    pub family: String,
    pub seed: u64,
    pub project: Project,
    pub ops: Vec<(Kind, Operation)>,
}

/// The result of carving a case.
#[derive(Debug, Default)]
pub struct Outcome {
    /// Operations that generated and passed.
    pub carved: usize,
    /// Operations refused with an allowed error, as `kind: error`.
    pub explained: Vec<String>,
    /// Everything else, each with the case's label.
    pub failures: Vec<String>,
    /// Pairs seated.
    pub seated: usize,
    /// Seat failures of an open issue ([`known_issue`]), each with the
    /// issue and the case.
    pub known: Vec<String>,
}

impl Outcome {
    /// Adds `other`'s counts and lines.
    pub fn absorb(&mut self, other: Outcome) {
        self.carved += other.carved;
        self.seated += other.seated;
        self.explained.extend(other.explained);
        self.failures.extend(other.failures);
        self.known.extend(other.known);
    }
}

/// The errors a valid design may still get (#464): each names a setting
/// the user chose that does not fit the design or the stock, says how to
/// change it, and is documented for users. Everything else is a defect:
/// above all the generator refusing its own move (`ConeOffMaterial`,
/// `ConeArcMove`, `OffMaterial`) or any other internal-consistency error.
pub fn explains(error: &CamError) -> bool {
    matches!(
        error,
        // The swept tool would leave the stock (a stock overflow): the
        // stock is sized round the design and the band, but a rounded
        // band's or a cut-out's reach is the user's to fit.
        CamError::OffStock { .. }
            // The male's cut-out end mill is wider than the band's flat
            // floor ring: the user raises `margin_mm` (the message says
            // to what). The margin is drawn at random, so it can be short.
            | CamError::InlayCutOutNoRoom { .. }
            // #495: the male's band runs past the stock, which clips it,
            // but the design is too near that edge for the band's room
            // there: the user moves the design or grows the stock (the
            // message says by how much).
            | CamError::InlayTooNearEdge { .. }
            // A cut-out's part is narrower than its end mill everywhere
            // (a tiny design): the user picks a smaller tool.
            | CamError::PartNarrowerThanTool { .. }
            // A cut-out round two of the design's parts whose band is
            // narrower than its end mill: the user picks a smaller tool
            // or moves the parts apart.
            | CamError::BandNarrowerThanTool { .. }
            // #681: an Inlay cut with a tapered ball nose whose design has a
            // part or a gap too narrow for the bit to round: the user widens
            // it, carves less deep or picks a finer tip (the message says
            // how wide it must be). A seed refused so is a pass of the
            // refusal, not a seat (`tapered::tapered_inlays_seat`).
            | CamError::InlayTooNarrowForBit { .. }
    )
}

/// Whether `error` is the generator refusing its own move: its own wall
/// (S17) or material (S9) test, or a V move it cannot test.
pub fn refuses_own_move(error: &CamError) -> bool {
    matches!(
        error,
        CamError::ConeOffMaterial { .. }
            | CamError::ConeArcMove { .. }
            | CamError::OffMaterial { .. }
    )
}

/// `design` as a case of `family`, its settings drawn from `seed`: one of
/// the bench V-bits; inlay depths that keep the male within the bit's
/// cone; margins, roundings, clearing passes and floors; millimetre or
/// inch programs (#469: the written quantum differs).
pub fn case(family: &str, seed: u64, design: Design) -> Case {
    let mut rng = Rng::new(seed ^ 0x5eed_0464);
    let angle_deg = *rng.pick(&V_BITS_DEG);
    let slope = (angle_deg / 2.0_f64).to_radians().tan();
    let cone_mm = 3.175 / slope;
    let units = if rng.chance(0.3) {
        Units::Inch
    } else {
        Units::Mm
    };
    let thickness_mm = 12.0;
    // Inlay values: the male engages `D − G + P`, at most 95 % of the
    // cone and 9 mm (the stock is 12 mm).
    let room_mm = (0.95 * cone_mm).min(9.0);
    let depth_mm = rng.range(0.4, 0.65) * room_mm;
    // The glue gap covers the female floor's ridges, `0.1 · D` at the
    // step-over the user guide asks for: the export's summary reports
    // them ("V-bit floor ridges"), and a plug on a smaller gap rests on
    // them. Since #527 they hold at the rings' corners too, so the gap is
    // drawn down to 1.0 times them, with no margin.
    let glue_fraction = rng.range(0.1, 0.4);
    let plug_fraction = rng.range(0.3, 0.95);
    // A small family's design (the CI tests') gets a narrower band, so its
    // male and seat check cost less.
    let small = family.starts_with("small");
    let margin_mm = rng.range(3.0, if small { 6.0 } else { 12.0 });
    let rounding_mm = rng.log_range(1.0, if small { 8.0 } else { 25.0 });
    let safe_z_mm = rng.range(3.0, 10.0);

    let b = bounds(&design.profiles);
    let room = margin_mm + rounding_mm.max(END_MILL_MM) + 8.0;
    let (w, h) = (b.max.x - b.min.x, b.max.y - b.min.y);
    let mut project = sample_project();
    project.name = format!("{family} {seed}");
    project.display_units = units;
    project.stock = Stock {
        width_mm: w + 2.0 * room,
        height_mm: h + 2.0 * room,
        thickness_mm: Some(thickness_mm),
        sides: dc_project::Sides::One,
    };
    let def = FeatureDefinition {
        id: DefinitionId::new("d1"),
        name: "Design".into(),
        shape: None,
        profiles: design.profiles.clone(),
        model: None,
    };
    project.definitions = std::collections::BTreeMap::from([(def.id.clone(), def)]);
    project.instances = vec![FeatureInstance {
        id: InstanceId::new("i1"),
        definition: DefinitionId::new("d1"),
        transform: Transform::translate(room - b.min.x, room - b.min.y),
        name: "Design".into(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: None,
        z_bottom_mm: None,
    }];
    project.tools = vec![
        Tool {
            id: ToolId::new("t1"),
            name: format!("{angle_deg}° V-bit"),
            cutter: ToolKind::VBit {
                included_angle_deg: angle_deg,
            },
            step_down_mm: None,
            step_over_fraction: Some(0.1),
            ..tool_6_35_upcut()
        },
        Tool {
            id: ToolId::new("t2"),
            name: "3.175 mm end mill".into(),
            diameter_mm: END_MILL_MM,
            step_down_mm: Some(rng.range(1.0, 3.0)),
            ..tool_6_35_upcut()
        },
    ];
    project.operations = Vec::new();
    let glue_gap_mm = glue_fraction * depth_mm;
    let plug_depth_mm = (room_mm - depth_mm + glue_gap_mm) * plug_fraction;
    // Arc fitting at export (S12) one time in three. It was drawn so while
    // the fit was slow on the V-bit's long level runs (#480); the draw
    // stays so every seed keeps the settings it is known by, and the CI
    // tests ([`super::run`]) fit arcs in every case.
    project.arc_fit_tolerance_mm = rng.chance(1.0 / 3.0).then_some(0.01);

    let pass = |rng: &mut Rng| ClearingPass {
        tool: ToolId::new("t2"),
        strategy: if rng.chance(0.75) {
            ClearanceStrategy::Offset
        } else {
            ClearanceStrategy::Raster {
                angle_deg: rng.range(0.0, 180.0),
            }
        },
        direction: if rng.chance(0.5) {
            CutDirection::Climb
        } else {
            CutDirection::Conventional
        },
        entry: if rng.chance(0.5) {
            Entry::Plunge
        } else {
            Entry::Ramp {
                angle_deg: rng.range(3.0, 20.0),
            }
        },
    };
    // #498: one Inlay cuts both boards. The female's case leaves the male
    // board unset, so only the female is cut; each male's cuts both, its
    // male on a board the stock's size and its own thickness, drawn from a
    // stream of its own so the other settings are drawn as before.
    let male_thickness_mm = Rng::new(seed ^ 0xb0a7_0498).range(10.0, 14.0);
    let inlay = |side: Board| InlayOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o1"),
        name: "Inlay".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t1"),
        male_board: match side {
            Board::Female => MaleBoard::default(),
            Board::Male => MaleBoard {
                width_mm: None,
                height_mm: None,
                thickness_mm: Some(male_thickness_mm),
            },
        },
        depth_mm: Some(depth_mm),
        glue_gap_mm: Some(glue_gap_mm),
        plug_depth_mm: Some(plug_depth_mm),
        margin_mm: Some(margin_mm),
        outline_rounding_mm: None,
        boundary: Vec::new(),
        clearing: Vec::new(),
        depth_passes: dc_project::DepthPasses::FullStepsFirst,
        // The user guide's step-over for an inlay's V-bit floor.
        step_over_fraction: Some(0.1),
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm,
        cut_out: None,
        face: dc_project::Face::Top,
        surface: None,
    };
    let female_clearing = if rng.chance(0.5) {
        vec![pass(&mut rng)]
    } else {
        Vec::new()
    };
    let rounded_clearing = if rng.chance(0.5) {
        vec![pass(&mut rng)]
    } else {
        Vec::new()
    };
    let cut_out_clearing = if rng.chance(0.5) {
        vec![pass(&mut rng)]
    } else {
        Vec::new()
    };
    let tabs = if rng.chance(0.5) {
        Some(TabSpec {
            placement: TabPlacement::Count {
                count: u8::try_from(rng.int(2, 4)).unwrap_or(2),
            },
            width_mm: rng.range(3.0, 8.0),
            height_mm: rng.range(1.0, 4.0),
            shape: TabShape::Rect,
            on_holes: false,
            avoid_corners: true,
        })
    } else {
        None
    };
    let open_clearing = vec![pass(&mut rng)];
    let carve = |rng: &mut Rng, start_depth_mm: f64, clearing: Vec<ClearingPass>| VCarveOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("o2"),
        name: "V-Carve".into(),
        enabled: true,
        targets: vec![InstanceId::new("i1")],
        tool: ToolId::new("t1"),
        strategy: if rng.chance(0.85) {
            VCarveStrategy::Medial
        } else {
            VCarveStrategy::Offset {
                step_over_mm: rng.range(0.1, 0.8),
                direction: CutDirection::Climb,
            }
        },
        clearing,
        depth_passes: dc_project::DepthPasses::FullStepsFirst,
        // The flank engages from the stock top, start depth and all (an
        // external clearing does not count, `v_bit_cone_exceeded`): at
        // most 90 % of the cone, and 6 mm.
        flat_depth_mm: Some(rng.range(0.1, 1.0) * ((0.9 * cone_mm).min(6.0) - start_depth_mm)),
        start_depth_mm,
        start_plane_cleared_externally: start_depth_mm > 0.0,
        step_over_fraction: Some(rng.range(0.1, 0.4)),
        machining_order: MachiningOrder::FullDepthFirst,
        through_cut_allowance_mm: 0.0,
        safe_z_mm,
        face: dc_project::Face::Top,
        surface_models: Vec::new(),
    };
    let top_clearing = if rng.chance(0.5) {
        vec![pass(&mut rng)]
    } else {
        Vec::new()
    };
    let top = carve(&mut rng, 0.0, top_clearing);
    let start_clearing = if rng.chance(0.5) {
        vec![pass(&mut rng)]
    } else {
        Vec::new()
    };
    let start_depth_mm = rng.range(0.1, 0.5) * (0.9 * cone_mm).min(6.0);
    let start = carve(&mut rng, start_depth_mm, start_clearing);
    let ops = vec![
        (
            Kind::Female,
            Operation::Inlay(InlayOp {
                clearing: female_clearing,
                ..inlay(Board::Female)
            }),
        ),
        (Kind::MaleVWall, Operation::Inlay(inlay(Board::Male))),
        (
            Kind::MaleOpenEdge,
            Operation::Inlay(InlayOp {
                clearing: open_clearing,
                ..inlay(Board::Male)
            }),
        ),
        (
            Kind::MaleRounded,
            Operation::Inlay(InlayOp {
                clearing: rounded_clearing,
                outline_rounding_mm: Some(rounding_mm),
                ..inlay(Board::Male)
            }),
        ),
        (
            Kind::MaleCutOut,
            Operation::Inlay(InlayOp {
                clearing: cut_out_clearing,
                cut_out: Some(InlayCutOut {
                    tool: ToolId::new("t2"),
                    tabs,
                    through_cut_allowance_mm: 0.2,
                }),
                ..inlay(Board::Male)
            }),
        ),
        (Kind::VCarveTop, Operation::VCarve(top)),
        (Kind::VCarveStart, Operation::VCarve(start)),
    ];
    let mut label = format!(
        "{family} seed {seed:#x}: {angle_deg}° V-bit, {units:?}, D {depth_mm:.3} G {glue_gap_mm:.3} P {plug_depth_mm:.3} M {margin_mm:.2} R {rounding_mm:.2}, male board {male_thickness_mm:.2} mm"
    );
    for note in &design.notes {
        let _ = write!(label, "\n    {note}");
    }
    Case {
        label,
        family: family.to_owned(),
        seed,
        project,
        ops,
    }
}

/// `project` with `op` as its only operation.
fn with_op(project: &Project, op: &Operation) -> Project {
    let mut p = project.clone();
    p.operations = vec![op.clone()];
    p
}

/// A panic's message.
fn message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_else(|| "a panic".into())
}

/// Generates `op` in `project`, which holds it.
fn generate(project: &Project, op: &Operation) -> Result<Vec<ToolRun>, CamError> {
    match op {
        Operation::Inlay(i) => generate_inlay(project, i).map(|(runs, _)| runs),
        Operation::VCarve(v) => generate_vcarve(project, v).map(|(runs, _)| runs),
        _ => unreachable!("the stress tests carve and inlay only"),
    }
}

/// The open issue a seat failure of `case` is, if any. Each is a class
/// the sweep found that this PR does not fix, filed with its own
/// reproduction and an ignored regression test; a failure matching one is
/// reported, not failed, and the issue's fix removes its line here.
/// Nothing else is excused: a generation, safety or panic failure never
/// is.
fn known_issue(case: &Case, kind: Kind) -> Option<u32> {
    KNOWN_CASES
        .iter()
        .find(|&&(family, seed, k, _)| case.family == family && case.seed == seed && k == kind)
        .map(|&(.., issue)| issue)
}

/// Seat failures of the sweeps' designs, each with the open issue it is
/// filed under: family, seed, operation, issue. None is open: #705's
/// (the tapered sweep's lettering `0x60`, Fine bit) seats since its fix
/// (`tapered::lettering_0x60_seats_at_a_rounded_point`).
const KNOWN_CASES: [(&str, u64, Kind, u32); 0] = [];

/// The validation problems a valid design may still raise with the
/// settings drawn: as [`explains`], each names a setting that does not
/// fit and how to change it. `inlay_cut_out_no_room` is
/// [`CamError::InlayCutOutNoRoom`], which validation reports first.
const EXPLAINED_PROBLEMS: [&str; 2] = [
    "inlay_cut_out_no_room",
    // #604: a drawn boundary too tight round the design (a contour a few
    // millimetres out of a design with near parts is drawn at random).
    "inlay_boundary_crosses_design",
];

/// The seat check's grid step, mm, as [`carve`] reads every pair.
const SEAT_GRID_MM: f64 = 0.1;

/// The accepted limit of a program's written places at a very sharp corner
/// (#499, #559; accepted by the maintainer on #438, for inch programs and
/// then for millimetre ones): a description of the corner when `case`'s
/// binding cell `seat_at` (the female's frame) lies where such a corner
/// can hold the plug up, for its bit and its program's places; `None`
/// otherwise, when the failure is a failure.
///
/// A program writes every point to its places, which can move it by `w =
/// quantum / √2`: 0.0007 mm at three millimetre places, 0.0018 mm at four
/// inch places. So a groove into a corner of angle `θ` stops where its tip
/// is `w` from both walls (#469), `w / sin(θ/2)` from the tip, unless a
/// point the program writes exactly lies nearer inside (#499's grid
/// start, which the grid's coarseness cannot promise). Above its start
/// plane the plug keeps the wood beyond: `w (1/sin(θ/2) − 1)` sideways,
/// `1 / tan(α/2)` times that in height. That stays within [`SEAT_MM`] for
/// every corner exactly when `θ ≥ N` with
///
/// `N = 2 asin(w / (SEAT_MM · tan(α/2) + w))`,
///
/// for each bit from its own `α` and the program's own `w`:
///
/// | Bit | 3 mm places | 4 inch places |
/// | --- | --- | --- |
/// | 15° | 11.1° | 24.8° |
/// | 30° | 5.7° | 13.6° |
///
/// The 60° and 90° bits are not excused: they are held to `SEAT_MM`
/// everywhere (#589).
///
/// Four millimetre places, which the Inlay chapter suggests for narrow-bit
/// inlays with very sharp points, take the 15° bit's down to 1.2°. A
/// corner sharper than `N` is a vertex of the design (as drawn, arcs
/// flattened at the project's tolerance) whose two edges meet at less
/// than `N` on either side: a point of the design, or a notch in it.
///
/// The cell that binds need not be at the tip. The plug's flank all down
/// the side of an uncut tip stands proud by the same height, up to the
/// plug's top, `D − G` above its start plane, which lies `(D − G) ·
/// tan(α/2)` out from the outline (lettering `0x4f`'s bound 0.7 mm from
/// its hairline point). So the cell must lie within that, the margin's
/// stop `w / sin(θ/2)`, and one cell's diagonal of such a corner.
pub fn written_grid_corner(case: &Case, female: &InlayOp, seat_at: Point) -> Option<String> {
    let project = &case.project;
    let ToolKind::VBit { included_angle_deg } = project.tools.first()?.cutter else {
        return None;
    };
    if included_angle_deg > 30.0 {
        return None;
    }
    let slope = (included_angle_deg / 2.0).to_radians().tan();
    let w_mm = project
        .post_processor
        .decimal_places
        .quantum_mm(project.display_units)
        * std::f64::consts::FRAC_1_SQRT_2;
    let sharpest_rad = 2.0 * (w_mm / (SEAT_MM * slope + w_mm)).asin();
    let plug_mm = female.depth_mm? - female.glue_gap_mm?;
    let instance = project.instances.first()?;
    let profiles = &project.definitions.get(&instance.definition)?.profiles;
    for profile in profiles {
        let placed = instance
            .transform
            .apply_polyline(profile)
            .ok()?
            .with_arcs_flattened(project.flatten_tolerance_mm);
        let points: Vec<Point> = placed.vertices().iter().map(|v| v.point()).collect();
        let n = points.len();
        for (k, &p) in points.iter().enumerate() {
            let (prev, next) = (points[(k + n - 1) % n], points[(k + 1) % n]);
            let (a, b) = (prev - p, next - p);
            let (la, lb) = (a.length(), b.length());
            if la <= 0.0 || lb <= 0.0 {
                continue;
            }
            let angle_rad = (a.dot(b) / (la * lb)).clamp(-1.0, 1.0).acos();
            if angle_rad >= sharpest_rad {
                continue;
            }
            let reach_mm = plug_mm * slope
                + w_mm / (angle_rad / 2.0).sin()
                + SEAT_GRID_MM * std::f64::consts::SQRT_2;
            if p.distance_to(seat_at) <= reach_mm {
                return Some(format!(
                    "a {:.1}° corner at {p:?}, {:.3} mm from the binding cell (sharper than {:.1}°, within {reach_mm:.3} mm)",
                    angle_rad.to_degrees(),
                    p.distance_to(seat_at),
                    sharpest_rad.to_degrees()
                ));
            }
        }
    }
    None
}

/// Generates and checks every operation of `case`; with `full` false,
/// only generation is tried and only the generator refusing its own move
/// is a failure (`generator_never_refuses_its_own_move`). With
/// `STRESS_VERBOSE` set, each step's time goes to stderr.
pub fn carve(case: &Case, seats: Seats, full: bool) -> Outcome {
    let mut out = Outcome::default();
    let fail = |out: &mut Outcome, kind: Kind, what: String| {
        out.failures
            .push(format!("{kind:?} of {}\n  {what}", case.label));
    };
    let verbose = std::env::var_os("STRESS_VERBOSE").is_some();
    let started = std::time::Instant::now();
    let lap = |what: &str, kind: Kind| {
        if verbose {
            eprintln!(
                "  seed {:#x} {kind:?}: {what} by {:.2?}",
                case.seed,
                started.elapsed()
            );
        }
    };
    let mut males: Vec<(Kind, Project, InlayOp, Vec<ToolRun>)> = Vec::new();
    for (kind, op) in &case.ops {
        let kind = *kind;
        let project = with_op(&case.project, op);
        let problems: Vec<Problem> = validate(&project)
            .into_iter()
            .filter(Problem::is_error)
            .collect();
        if !problems.is_empty() {
            if problems
                .iter()
                .all(|p| EXPLAINED_PROBLEMS.contains(&p.code()))
            {
                out.explained.push(format!("{kind:?}: {problems:?}"));
            } else {
                fail(
                    &mut out,
                    kind,
                    format!("the project is not valid: {problems:?}"),
                );
            }
            continue;
        }
        let generated = catch_unwind(AssertUnwindSafe(|| generate(&project, op)));
        lap("generated", kind);
        let runs = match generated {
            Ok(Ok(runs)) => runs,
            Ok(Err(e)) if explains(&e) => {
                out.explained.push(format!("{kind:?}: {e}"));
                continue;
            }
            Ok(Err(e)) => {
                if full || refuses_own_move(&e) {
                    fail(&mut out, kind, format!("generation fails: {e}\n  {e:?}"));
                }
                continue;
            }
            Err(p) => {
                fail(
                    &mut out,
                    kind,
                    format!("generation panics: {}", message(&*p)),
                );
                continue;
            }
        };
        if !full {
            out.carved += 1;
            continue;
        }
        let checked = catch_unwind(AssertUnwindSafe(|| {
            for run in &runs {
                assert_run_safe(run, &project, op);
            }
        }));
        if let Err(p) = checked {
            fail(&mut out, kind, format!("assert_run_safe: {}", message(&*p)));
            continue;
        }
        let emit_ops: Vec<EmitOp> = runs
            .iter()
            .map(|run| EmitOp {
                op: op.clone(),
                tool: project
                    .tools
                    .iter()
                    .find(|t| t.id == run.tool)
                    .cloned()
                    .expect("the run's tool"),
                toolpath: run.toolpath.clone(),
                holes: None,
                label: run.label.clone(),
                board: run.board,
                face: dc_project::Face::Top,
            })
            .collect();
        match catch_unwind(AssertUnwindSafe(|| {
            emit_programs(&project, &emit_ops, ProgramSplit::ProgramPerTool, DATE)
        })) {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => {
                fail(&mut out, kind, format!("the safety pass: {e}\n  {e:?}"));
                continue;
            }
            Err(p) => {
                fail(&mut out, kind, format!("emission panics: {}", message(&*p)));
                continue;
            }
        }
        lap("passed S1–S19", kind);
        out.carved += 1;
        // #498: a male's case cuts both boards from its one Inlay, which
        // is the pair seated.
        if let Operation::Inlay(inlay) = op
            && kind != Kind::Female
        {
            males.push((kind, project, inlay.clone(), runs));
        }
    }
    let chosen: Vec<&(Kind, Project, InlayOp, Vec<ToolRun>)> = match seats {
        Seats::None => Vec::new(),
        Seats::All => males.iter().collect(),
        Seats::One => {
            #[allow(clippy::cast_possible_truncation, reason = "a small count")]
            let pick = (case.seed % 4) as usize;
            males
                .iter()
                .skip(pick % males.len().max(1))
                .take(1)
                .collect()
        }
    };
    for (kind, project, inlay, runs) in chosen {
        let seated = catch_unwind(AssertUnwindSafe(|| fit(project, inlay, runs, 0.1)));
        lap("seated", *kind);
        match seated {
            Ok(f) if f.is_flush() => out.seated += 1,
            Ok(f) => {
                let what = format!(
                    "the plug stands {:.3} mm proud at {:?} (the male's share {:.3} mm at {:?}); at most {SEAT_MM}",
                    f.seat_mm, f.seat_at, f.male_mm, f.male_at
                );
                let limit = written_grid_corner(case, inlay, f.seat_at);
                match (known_issue(case, *kind), limit) {
                    (Some(issue), _) => out
                        .known
                        .push(format!("#{issue}: {kind:?} of {}\n  {what}", case.label)),
                    (None, Some(corner)) => out.known.push(format!(
                        "written-grid limit (#438, #559): {kind:?} of {}\n  {what}\n  {corner}",
                        case.label
                    )),
                    (None, None) => fail(&mut out, *kind, what),
                }
            }
            Err(p) => fail(
                &mut out,
                *kind,
                format!("the seat check panics: {}", message(&*p)),
            ),
        }
    }
    out
}
