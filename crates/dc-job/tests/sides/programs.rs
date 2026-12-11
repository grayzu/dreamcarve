// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Programs a side, for the 2.5D operations
//! (`docs/specs/phase-7/two-sided-design.md`, "Test plan → Programs a
//! side, 2.5D (slice 26)"; functional acceptance 196, 197, 204 and 205;
//! S28 and S30).
//!
//! The fixture is a plaque in 100 × 60 × 18 mm stock, the design's worked
//! example, with nothing placed symmetrically, so a missing or doubled
//! mirror moves every number. What a bottom-side operation should cut is
//! never read from [`dc_project::Turn`] here: each expected point is
//! mirrored by hand ([`by_hand`]), and each expected toolpath is the
//! top-side toolpath of a one-sided project whose drawing was mirrored by
//! hand ([`mirrored_by_hand`]) with `dc-geometry`'s own mirrors. That is
//! the right oracle for handedness: the stock turned over is a real
//! rotation of a real solid, so cutting its bottom face is cutting the
//! top face of the mirrored drawing, climb for climb and arc for arc, by
//! generators that have always cut mirrored instances.

use dc_gcode::parse::{MachineMove, MotionKind};
use dc_gcode::transform::MachineTransform;
use dc_geometry::{Point, Point3, Polyline, Transform, Vertex};
use dc_job::{EmitOp, MoveKind, Program, ProgramSplit, Toolpath};
use dc_project::Depth;
use dc_project::test_support::{
    sample_bore, sample_drill, sample_engrave, sample_inlay, sample_pocket, sample_project,
    sample_tab, sample_v_carve, tool_v_bit_90,
};
use dc_project::{
    ClearanceStrategy, CutDirection, DefinitionId, Entry, Face, FeatureDefinition, FeatureInstance,
    Flip, InstanceId, Lead, Operation, OperationId, OriginXy, PathPoint, PlacedTab,
    PostProcessorRef, Project, Side, Sides, StartAt, Stock, Turn,
};

use crate::common::DATE;

/// The stock, mm: the design's worked example.
const W: f64 = 100.0;
const H: f64 = 60.0;
const T: f64 = 18.0;

/// The six bundled post-processors.
const POSTS: [&str; 6] = ["generic", "grbl", "grblhal", "linuxcnc", "mach3", "uccnc"];

const FLIPS: [Flip; 2] = [Flip::LeftToRight, Flip::FrontToBack];

/// The part's rectangle `i1`, 50 × 30 with its corner at (10, 12).
const PART: (f64, f64, f64, f64) = (10.0, 12.0, 60.0, 42.0);
/// The hole `i2`: a circle of radius 4 at (22, 22), inside the part.
const HOLE: Point = Point { x: 22.0, y: 22.0 };
const HOLE_RADIUS_MM: f64 = 4.0;
/// The pocket's rectangle `i3`, 24 × 12 with its corner at (30, 26),
/// inside the part.
const POCKET: (f64, f64, f64, f64) = (30.0, 26.0, 54.0, 38.0);
/// The disc `i6`: a circle of radius 9 at (80, 18), a round part.
const DISC: Point = Point { x: 80.0, y: 18.0 };
/// The cutter's radius, mm: the sample's 6.35 mm end mill.
const TOOL_RADIUS_MM: f64 = 3.175;

/// The mirror of the bottom side, written out here and nowhere taken
/// from the engine: left to right `(x, y) → (W − x, y)`, front to back
/// `(x, y) → (x, H − y)`.
fn by_hand(flip: Flip, p: Point) -> Point {
    match flip {
        Flip::LeftToRight => Point::new(W - p.x, p.y),
        Flip::FrontToBack => Point::new(p.x, H - p.y),
    }
}

/// The plaque, two-sided and turned over by `flip`, with no operation:
/// the part `i1`, the hole `i2`, the pocket `i3`, an open path `i4`
/// (three points right of the part), a small rectangle `i5` to carve,
/// and the disc `i6`; the sample's end mill `t1` and a 90° V-bit `t2`.
fn plaque(flip: Flip) -> Project {
    let mut project = sample_project();
    project.name = "Plaque".into();
    project.stock = Stock {
        width_mm: W,
        height_mm: H,
        thickness_mm: Some(T),
        sides: Sides::Two { flip },
    };
    project.tools.push(tool_v_bit_90());
    project.operations.clear();
    project.definitions.clear();
    project.instances.clear();
    let open = Polyline::new(
        vec![
            Vertex::new(66.0, 34.0, 0.0),
            Vertex::new(84.0, 44.0, 0.0),
            Vertex::new(74.0, 54.0, 0.0),
        ],
        false,
    );
    let shapes = [
        (
            "1",
            Polyline::rect(Point::new(0.0, 0.0), 50.0, 30.0),
            (PART.0, PART.1),
        ),
        (
            "2",
            Polyline::circle(Point::new(0.0, 0.0), HOLE_RADIUS_MM),
            (HOLE.x, HOLE.y),
        ),
        (
            "3",
            Polyline::rect(Point::new(0.0, 0.0), 24.0, 12.0),
            (POCKET.0, POCKET.1),
        ),
        ("4", open, (0.0, 0.0)),
        (
            "5",
            Polyline::rect(Point::new(0.0, 0.0), 8.0, 5.0),
            (14.0, 48.0),
        ),
        (
            "6",
            Polyline::circle(Point::new(0.0, 0.0), 9.0),
            (DISC.x, DISC.y),
        ),
    ];
    for (n, profile, at) in shapes {
        let definition = DefinitionId::new(format!("d{n}"));
        project.definitions.insert(
            definition.clone(),
            FeatureDefinition {
                id: definition.clone(),
                name: format!("Shape {n}"),
                shape: None,
                profiles: vec![profile],
                model: None,
            },
        );
        project.instances.push(FeatureInstance {
            id: InstanceId::new(format!("i{n}")),
            definition,
            transform: Transform::translate(at.0, at.1),
            name: format!("Shape {n}"),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: None,
            z_bottom_mm: None,
        });
    }
    project
}

/// The sample's Profile, through the plaque's 18 mm, of `target`.
fn profile(id: &str, target: &str) -> dc_project::ProfileOp {
    let Some(Operation::Profile(mut op)) = sample_project().operations.into_iter().next() else {
        panic!("the sample project starts with a Profile");
    };
    op.id = OperationId::new(id);
    op.targets = vec![InstanceId::new(target)];
    op.depth = Some(Depth::Mm(T));
    op
}

fn targeting<O>(
    mut op: O,
    id: &str,
    target: &str,
    set: impl FnOnce(&mut O, OperationId, Vec<InstanceId>),
) -> O {
    set(&mut op, OperationId::new(id), vec![InstanceId::new(target)]);
    op
}

fn pocket(id: &str) -> dc_project::PocketOp {
    targeting(sample_pocket(), id, "i3", |op, id, targets| {
        op.id = id;
        op.targets = targets;
        op.depth = Some(Depth::Mm(5.0));
    })
}

fn drill(id: &str) -> dc_project::DrillOp {
    targeting(sample_drill(), id, "i2", |op, id, targets| {
        op.id = id;
        op.targets = targets;
        op.depth = Some(Depth::Mm(7.0));
    })
}

fn bore(id: &str) -> dc_project::BoreOp {
    targeting(sample_bore(), id, "i2", |op, id, targets| {
        op.id = id;
        op.targets = targets;
        op.depth = Some(Depth::Mm(7.0));
    })
}

/// `project` with `operations`, each on the side it says.
fn with(mut project: Project, operations: Vec<Operation>) -> Project {
    project.operations = operations;
    project
}

/// `project`'s flip.
fn flip_of(project: &Project) -> Flip {
    project.stock.sides.flip().expect("two sides")
}

/// The drawing of `project` mirrored by hand, as a project with one
/// side: every instance followed by `dc-geometry`'s own mirror about the
/// flip line, every operation and Profile tab on the top, and the project
/// points inside operations at their [`by_hand`]. What lies on the
/// machine when the stock is turned over, drawn as a new job. Tabs are in
/// definition space and follow their instance.
fn mirrored_by_hand(project: &Project) -> Project {
    let flip = flip_of(project);
    let mirror = match flip {
        Flip::LeftToRight => Transform::mirror_x_about(W / 2.0),
        Flip::FrontToBack => Transform::mirror_y_about(H / 2.0),
    };
    let mut mirrored = project.clone();
    mirrored.stock.sides = Sides::One;
    for instance in &mut mirrored.instances {
        instance.transform = instance.transform.then(mirror);
    }
    for tab in &mut mirrored.tabs {
        tab.face = Face::Top;
    }
    let near = |x_mm: f64, y_mm: f64| by_hand(flip, Point::new(x_mm, y_mm));
    mirrored.operations = mirrored
        .operations
        .into_iter()
        .map(|op| {
            let op = match op {
                Operation::Profile(mut op) => {
                    if let StartAt::Near { x_mm, y_mm } = op.start {
                        let at = near(x_mm, y_mm);
                        op.start = StartAt::Near {
                            x_mm: at.x,
                            y_mm: at.y,
                        };
                    }
                    Operation::Profile(op)
                }
                Operation::Engrave(mut op) => {
                    for point in [&mut op.enter, &mut op.leave] {
                        if let PathPoint::Near { x_mm, y_mm } = *point {
                            let at = near(x_mm, y_mm);
                            *point = PathPoint::Near {
                                x_mm: at.x,
                                y_mm: at.y,
                            };
                        }
                    }
                    Operation::Engrave(op)
                }
                other => other,
            };
            op.with_face(Face::Top)
        })
        .collect();
    mirrored
}

/// The runs of operation `id` of `project`, which generates without an
/// error in a project validation accepts.
fn runs_of(project: &Project, id: &str) -> Vec<EmitOp> {
    let validation = dc_job::validation(project);
    assert!(!validation.has_errors(), "{id}: {:?}", validation.errors);
    let generated = dc_job::generate_operation(project, &OperationId::new(id));
    assert!(
        !generated.findings.has_errors(),
        "{id}: {:?}",
        generated.findings.errors
    );
    assert!(!generated.runs.is_empty(), "{id}: no run");
    generated.runs
}

/// The one toolpath of operation `id` of `project`.
fn toolpath_of(project: &Project, id: &str) -> Toolpath {
    let mut runs = runs_of(project, id);
    assert_eq!(runs.len(), 1, "{id}");
    runs.remove(0).toolpath
}

/// Holds `got` to `want`, move for move: the same kinds, the same feeds,
/// every end point and arc centre within `tolerance_mm`.
fn assert_same_moves(got: &Toolpath, want: &Toolpath, tolerance_mm: f64, what: &str) {
    assert_eq!(got.moves.len(), want.moves.len(), "{what}: move count");
    assert!(
        got.moves.iter().any(|mv| mv.feed_mm_min.is_some()),
        "{what}: nothing is cut"
    );
    for (k, (a, b)) in got.moves.iter().zip(&want.moves).enumerate() {
        let near = |p: Point, q: Point| (p.x - q.x).hypot(p.y - q.y) <= tolerance_mm;
        let same_kind = match (a.kind, b.kind) {
            (MoveKind::Rapid, MoveKind::Rapid) | (MoveKind::Linear, MoveKind::Linear) => true,
            (MoveKind::ArcCw { centre: p }, MoveKind::ArcCw { centre: q })
            | (MoveKind::ArcCcw { centre: p }, MoveKind::ArcCcw { centre: q }) => near(p, q),
            (MoveKind::Dwell { seconds: s }, MoveKind::Dwell { seconds: t }) => {
                (s - t).abs() < 1e-12
            }
            _ => false,
        };
        assert!(
            same_kind,
            "{what}: move {k} is {:?}, not {:?}",
            a.kind, b.kind
        );
        assert!(
            near(a.to.xy(), b.to.xy()) && (a.to.z - b.to.z).abs() <= tolerance_mm,
            "{what}: move {k} ends at {:?}, not {:?}",
            a.to,
            b.to
        );
        assert_eq!(a.feed_mm_min, b.feed_mm_min, "{what}: move {k}'s feed");
    }
}

/// Every kind of 2.5D operation that cuts either side, each with the
/// settings a mirror could break: both cut directions, the three sides
/// of a closed outline and the two of an open path, a lead, a ramp, an
/// explicit start, tabs a request spaces from the start and tabs placed
/// by hand, a raster's angle, a point on an engraved path. With each,
/// the Profile tabs it reads.
fn every_kind() -> Vec<(&'static str, Operation, Vec<PlacedTab>)> {
    let lead = Lead {
        radius_mm: 3.0,
        sweep_deg: 90.0,
        lead_out: true,
        overcut_mm: 1.0,
    };
    let mut cases: Vec<(&'static str, Operation, Vec<PlacedTab>)> = Vec::new();
    // Outside, climb, four tabs spaced along the travel from the start.
    cases.push((
        "profile outside climb, requested tabs",
        Operation::Profile(profile("k", "i1")),
        Vec::new(),
    ));
    // Outside, conventional, led in and out at a start named by a point.
    let mut op = profile("k", "i1");
    op.direction = CutDirection::Conventional;
    op.lead = Some(lead.clone());
    op.tabs = None;
    op.start = StartAt::Near {
        x_mm: 60.0,
        y_mm: 30.0,
    };
    cases.push((
        "profile outside conventional, lead, start near",
        Operation::Profile(op),
        Vec::new(),
    ));
    // Outside, climb, from the outline's first vertex as drawn, with two
    // tabs placed by hand in definition space.
    let mut op = profile("k", "i1");
    op.tabs = None;
    op.start = StartAt::FirstVertex;
    cases.push((
        "profile outside climb, first vertex, placed tabs",
        Operation::Profile(op),
        vec![
            sample_tab("tab1", 20.0, 0.0),
            sample_tab("tab2", 50.0, 20.0),
        ],
    ));
    for (name, side, direction, entry) in [
        (
            "profile inside climb, ramp",
            Side::Inside,
            CutDirection::Climb,
            Entry::Ramp { angle_deg: 10.0 },
        ),
        (
            "profile inside conventional",
            Side::Inside,
            CutDirection::Conventional,
            Entry::Plunge,
        ),
        (
            "profile on line climb",
            Side::OnLine,
            CutDirection::Climb,
            Entry::Plunge,
        ),
        (
            "profile on line conventional, ramp",
            Side::OnLine,
            CutDirection::Conventional,
            Entry::Ramp { angle_deg: 10.0 },
        ),
    ] {
        let mut op = profile("k", "i1");
        op.side = side;
        op.direction = direction;
        op.entry = entry;
        op.tabs = None;
        op.depth = Some(Depth::Mm(6.0));
        cases.push((name, Operation::Profile(op), Vec::new()));
    }
    for (name, side, direction) in [
        (
            "profile open path left climb",
            Side::Left,
            CutDirection::Climb,
        ),
        (
            "profile open path right conventional",
            Side::Right,
            CutDirection::Conventional,
        ),
        (
            "profile open path left conventional",
            Side::Left,
            CutDirection::Conventional,
        ),
    ] {
        let mut op = profile("k", "i4");
        op.side = side;
        op.direction = direction;
        op.tabs = None;
        op.depth = Some(Depth::Mm(4.0));
        cases.push((name, Operation::Profile(op), Vec::new()));
    }
    // A round part: arcs all the way round.
    for (name, direction) in [
        ("profile disc climb", CutDirection::Climb),
        ("profile disc conventional", CutDirection::Conventional),
    ] {
        let mut op = profile("k", "i6");
        op.direction = direction;
        op.tabs = None;
        op.lead = Some(lead.clone());
        cases.push((name, Operation::Profile(op), Vec::new()));
    }
    for (name, strategy, direction, entry) in [
        (
            "pocket offset climb",
            ClearanceStrategy::Offset,
            CutDirection::Climb,
            Entry::Plunge,
        ),
        (
            "pocket offset conventional, ramp",
            ClearanceStrategy::Offset,
            CutDirection::Conventional,
            Entry::Ramp { angle_deg: 10.0 },
        ),
        (
            "pocket raster 30 degrees",
            ClearanceStrategy::Raster { angle_deg: 30.0 },
            CutDirection::Climb,
            Entry::Plunge,
        ),
    ] {
        let mut op = pocket("k");
        op.strategy = strategy;
        op.direction = direction;
        op.entry = entry;
        cases.push((name, Operation::Pocket(op), Vec::new()));
    }
    cases.push(("drill", Operation::Drill(drill("k")), Vec::new()));
    for (name, direction) in [
        ("bore climb", CutDirection::Climb),
        ("bore conventional", CutDirection::Conventional),
    ] {
        let mut op = bore("k");
        op.direction = direction;
        cases.push((name, Operation::Bore(op), Vec::new()));
    }
    let mut op = targeting(sample_engrave(), "k", "i4", |op, id, targets| {
        op.id = id;
        op.targets = targets;
    });
    cases.push((
        "engrave open path",
        Operation::Engrave(op.clone()),
        Vec::new(),
    ));
    op.targets = vec![InstanceId::new("i1")];
    op.enter = PathPoint::Near {
        x_mm: 60.0,
        y_mm: 20.0,
    };
    cases.push((
        "engrave outline, entered near a point",
        Operation::Engrave(op),
        Vec::new(),
    ));
    cases.push((
        "v-carve",
        Operation::VCarve(targeting(sample_v_carve(), "k", "i5", |op, id, targets| {
            op.id = id;
            op.targets = targets;
        })),
        Vec::new(),
    ));
    // An Inlay with its male: the female in the side's view, the male
    // from that same view on the male board, which is never turned over.
    let mut both = targeting(sample_inlay(), "k", "i5", |op, id, targets| {
        op.id = id;
        op.targets = targets;
    });
    both.plug_depth_mm = Some(0.9);
    both.male_board.thickness_mm = Some(8.0);
    cases.push(("inlay, female and male", Operation::Inlay(both), Vec::new()));
    cases.push((
        "inlay female",
        Operation::Inlay(targeting(sample_inlay(), "k", "i5", |op, id, targets| {
            op.id = id;
            op.targets = targets;
        })),
        Vec::new(),
    ));
    cases
}

/// S30, for every 2.5D kind and both flips: the toolpath of an operation
/// on the bottom side equals, move for move within 10⁻⁶ mm, its toolpath
/// on the top of the drawing mirrored by hand; and the same operation on
/// the top of the project, turned over twice, is its own toolpath. So no
/// generator needs to know of sides: climb stays climb, an arc keeps its
/// sense, a lead, a ramp, a start and a tab are where the mirrored
/// drawing has them.
#[test]
fn a_bottom_operation_is_the_top_operation_of_the_mirrored_drawing() {
    for flip in FLIPS {
        for (name, operation, tabs) in every_kind() {
            let what = format!("{name}, {}", flip.describe());
            let mut bottom = with(
                plaque(flip),
                vec![operation.clone().with_face(Face::Bottom)],
            );
            bottom.tabs = tabs
                .iter()
                .cloned()
                .map(|tab| PlacedTab {
                    face: Face::Bottom,
                    ..tab
                })
                .collect();
            let by_hand = mirrored_by_hand(&bottom);
            assert!(by_hand.stock.sides.is_one(), "{what}");
            let got = runs_of(&bottom, "k");
            let want = runs_of(&by_hand, "k");
            assert_eq!(got.len(), want.len(), "{what}: runs");
            for (got, want) in got.iter().zip(&want) {
                assert_eq!(got.face, Face::Bottom, "{what}");
                assert_eq!(want.face, Face::Top, "{what}");
                assert_eq!((got.board, &got.label), (want.board, &want.label), "{what}");
                assert_eq!(
                    got.op.face(),
                    Face::Top,
                    "{what}: as its side's view has it"
                );
                assert_same_moves(&got.toolpath, &want.toolpath, 1e-6, &what);
            }

            // On the top of the same stock it is cut as in a project
            // with one side, and turned over twice it is itself.
            let mut top = with(plaque(flip), vec![operation]);
            top.tabs = tabs;
            let own = runs_of(&top, "k");
            let mut one_sided = top.clone();
            one_sided.stock.sides = Sides::One;
            let twice = top.turned().unwrap().turned().unwrap();
            let once = top.turned().unwrap();
            assert_eq!(once.operations[0].face(), Face::Bottom, "{what}");
            for ((own, plain), (twice, once)) in own.iter().zip(runs_of(&one_sided, "k")).zip(
                runs_of(&twice, "k")
                    .iter()
                    .zip(runs_of(&once.turned().unwrap(), "k")),
            ) {
                assert_eq!(own.face, Face::Top, "{what}");
                assert_eq!(
                    own.toolpath, plain.toolpath,
                    "{what}: the top side is the project"
                );
                assert_same_moves(
                    &twice.toolpath,
                    &own.toolpath,
                    1e-6,
                    &format!("{what}, twice"),
                );
                assert_same_moves(
                    &once.toolpath,
                    &own.toolpath,
                    1e-6,
                    &format!("{what}, twice"),
                );
            }
            // The bottom of the turned project is the top of the project.
            let back = runs_of(&once, "k");
            for (back, own) in back.iter().zip(&own) {
                assert_eq!(back.face, Face::Bottom, "{what}");
                assert_same_moves(
                    &back.toolpath,
                    &own.toolpath,
                    1e-6,
                    &format!("{what}, the bottom of the turned project"),
                );
            }
        }
    }
}

/// The moves of `program`, written for `project`, back in the frame they
/// were written from, mm: each with its kind, where it ends and, for an
/// arc, its centre. The top side's frame is project space; the bottom
/// side's is the stock turned over. Work zero is the same point of the
/// table for both, so one transform reads both.
pub(crate) fn written(
    project: &Project,
    program: &Program,
) -> Vec<(MotionKind, Point3, Option<Point>)> {
    let post = project
        .post_processor
        .resolve()
        .expect("a bundled post-processor");
    let transform = MachineTransform::new(project, &post).expect("a transform");
    let model = dc_gcode::CycleModel::of(&post);
    let moves: Vec<MachineMove> =
        dc_gcode::parse_motion_with(&program.text, &model).expect("the program parses");
    moves
        .into_iter()
        .filter_map(|mv| {
            let at = |p: dc_gcode::parse::MachinePosition| {
                Some(transform.to_project(Point3::new(p.x?, p.y?, p.z?), mv.units))
            };
            let to = at(mv.to)?;
            let centre = match (mv.kind, at(mv.from)) {
                (MotionKind::ArcCw | MotionKind::ArcCcw, Some(_)) => {
                    let (i, j) = (mv.arc.i.unwrap_or(0.0), mv.arc.j.unwrap_or(0.0));
                    let from = mv.from;
                    at(dc_gcode::parse::MachinePosition {
                        x: Some(from.x? + i),
                        y: Some(from.y? + j),
                        z: from.z,
                    })
                    .map(|c| c.xy())
                }
                _ => None,
            };
            Some((mv.kind, to, centre))
        })
        .collect()
}

/// The programs of `project`, built with no error, by side.
pub(crate) fn sides_of(
    project: &Project,
    split: ProgramSplit,
) -> (Vec<Program>, Vec<Program>, Vec<EmitOp>) {
    let built = dc_job::build(project, split, DATE);
    assert!(!built.findings.has_errors(), "{:?}", built.findings.errors);
    let generated = built.generated.expect("every operation generated");
    let (top, bottom): (Vec<Program>, Vec<Program>) = built
        .programs
        .into_iter()
        .partition(|program| program.face == Some(Face::Top));
    assert!(bottom.iter().all(|p| p.face == Some(Face::Bottom)));
    (top, bottom, generated)
}

/// Where a program's first plunge is, as its X and Y words say.
fn plunge_xy(program: &Program) -> (f64, f64) {
    let moves = dc_gcode::parse_motion(&program.text).expect("the program parses");
    let plunge = moves
        .iter()
        .find(|mv| mv.kind == MotionKind::Linear)
        .expect("a plunge");
    (plunge.to.x.unwrap(), plunge.to.y.unwrap())
}

/// Acceptance 196, with the numbers of the design's worked example: a
/// hole at (10, 20), drilled from each side, for both flips and for work
/// zero at the centre and at each corner. The top program writes the
/// point less work zero; the bottom program writes its mirror image
/// about the flip line less the same work zero, the same point of the
/// table.
#[test]
fn a_marked_point_is_cut_at_its_mirror_image() {
    let marked = Point::new(10.0, 20.0);
    for flip in FLIPS {
        for origin in [
            OriginXy::Centre,
            OriginXy::BottomLeft,
            OriginXy::BottomRight,
            OriginXy::TopLeft,
            OriginXy::TopRight,
        ] {
            let mut project = with(
                plaque(flip),
                vec![
                    Operation::Drill(drill("o1")),
                    Operation::Drill(drill("o2")).with_face(Face::Bottom),
                ],
            );
            project.origin.xy = origin.clone();
            let hole = project
                .instances
                .iter_mut()
                .find(|i| i.id.as_str() == "i2")
                .unwrap();
            hole.transform = Transform::translate(marked.x, marked.y);
            let (top, bottom, _) = sides_of(&project, ProgramSplit::ProjectDefault);
            let ([top], [bottom]) = (top.as_slice(), bottom.as_slice()) else {
                panic!("a program a side");
            };
            let zero = match origin {
                OriginXy::Centre => (50.0, 30.0),
                OriginXy::BottomLeft => (0.0, 0.0),
                OriginXy::BottomRight => (100.0, 0.0),
                OriginXy::TopLeft => (0.0, 60.0),
                OriginXy::TopRight => (100.0, 60.0),
                OriginXy::Custom { .. } => unreachable!(),
            };
            let mirror = by_hand(flip, marked);
            let what = format!("{}, zero {origin:?}", flip.describe());
            let near = |got: (f64, f64), want: (f64, f64)| {
                (got.0 - want.0).abs() < 1e-9 && (got.1 - want.1).abs() < 1e-9
            };
            let (wrote_top, wrote_bottom) = (plunge_xy(top), plunge_xy(bottom));
            assert!(
                near(wrote_top, (marked.x - zero.0, marked.y - zero.1)),
                "{what}: the top writes {wrote_top:?}"
            );
            assert!(
                near(wrote_bottom, (mirror.x - zero.0, mirror.y - zero.1)),
                "{what}: the bottom writes {wrote_bottom:?}"
            );
            // The table of the design, to the digit.
            let table = match (flip, origin) {
                (Flip::LeftToRight, OriginXy::Centre) => Some(((-40.0, -10.0), (40.0, -10.0))),
                (Flip::FrontToBack, OriginXy::Centre) => Some(((-40.0, -10.0), (-40.0, 10.0))),
                (Flip::LeftToRight, OriginXy::BottomLeft) => Some(((10.0, 20.0), (90.0, 20.0))),
                (Flip::FrontToBack, OriginXy::BottomLeft) => Some(((10.0, 20.0), (10.0, 40.0))),
                _ => None,
            };
            if let Some((top_xy, bottom_xy)) = table {
                assert!(
                    near(wrote_top, top_xy) && near(wrote_bottom, bottom_xy),
                    "{what}"
                );
            }
            // Depth is from the face that is up: 7 mm below Z zero, the
            // stock top, on both sides.
            for program in [top, bottom] {
                let deepest = dc_gcode::parse_motion(&program.text)
                    .unwrap()
                    .iter()
                    .filter_map(|mv| mv.to.z)
                    .fold(f64::INFINITY, f64::min);
                assert!((deepest + 7.0).abs() < 1e-9, "{what}: {deepest}");
            }
        }
    }
}

/// Acceptance 197 and S30: a Drill from the top and a Bore from the
/// bottom on one circle meet on one axis. The bottom program's circle
/// centre (the centre of every arc it writes), turned back, is the top
/// program's hole within 0.001 mm, on six post-processors and both
/// flips; the generated toolpaths agree within 10⁻⁹ mm.
#[test]
fn a_hole_from_both_sides_meets_itself() {
    for flip in FLIPS {
        for post in POSTS {
            let mut project = with(
                plaque(flip),
                vec![
                    Operation::Drill(drill("o1")),
                    Operation::Bore(bore("o2")).with_face(Face::Bottom),
                ],
            );
            project.post_processor = PostProcessorRef::latest(post).expect("bundled");
            let what = format!("{post}, {}", flip.describe());
            let (top, bottom, generated) = sides_of(&project, ProgramSplit::ProjectDefault);
            let ([top], [bottom]) = (top.as_slice(), bottom.as_slice()) else {
                panic!("{what}: a program a side");
            };
            // The top's hole, as written.
            let drilled: Vec<Point> = written(&project, top)
                .into_iter()
                .filter(|(kind, to, _)| *kind == MotionKind::Linear && to.z < T)
                .map(|(_, to, _)| to.xy())
                .collect();
            assert!(!drilled.is_empty(), "{what}");
            for at in &drilled {
                assert!(
                    (at.x - HOLE.x).hypot(at.y - HOLE.y) < 1e-3,
                    "{what}: drilled at {at:?}"
                );
            }
            // The bottom's circle, as written, turned back by hand.
            let centres: Vec<Point> = written(&project, bottom)
                .into_iter()
                .filter_map(|(_, _, centre)| centre)
                .collect();
            assert!(centres.len() > 3, "{what}: the bore writes arcs");
            let turn = Turn::of(&project).unwrap();
            for centre in centres {
                let back = by_hand(flip, centre);
                assert!(
                    (back.x - HOLE.x).hypot(back.y - HOLE.y) < 1e-3,
                    "{what}: the bore turns about {back:?}"
                );
                // The one mirror is the mirror written out here.
                let turned = turn.point(centre);
                assert!(
                    (turned.x - back.x).hypot(turned.y - back.y) < 1e-12,
                    "{what}"
                );
            }
            // Exactly, before any number is rounded for the program.
            let back = dc_job::sides::in_project_space(&project, &generated);
            let bored = back.iter().find(|run| run.face == Face::Bottom).unwrap();
            let mut arcs = 0;
            for mv in &bored.toolpath.moves {
                if let MoveKind::ArcCw { centre } | MoveKind::ArcCcw { centre } = mv.kind {
                    assert!(
                        (centre.x - HOLE.x).hypot(centre.y - HOLE.y) < 1e-9,
                        "{what}"
                    );
                    arcs += 1;
                }
            }
            assert!(arcs > 3, "{what}");
        }
    }
}

/// Whether `p` is in the rectangle `(x0, y0, x1, y1)` grown by `by_mm`.
fn within(rect: (f64, f64, f64, f64), by_mm: f64, p: Point) -> bool {
    p.x >= rect.0 - by_mm && p.x <= rect.2 + by_mm && p.y >= rect.1 - by_mm && p.y <= rect.3 + by_mm
}

/// The plaque of acceptance 205 and of the emitted-move tests: on the
/// top a through Profile `o1` round the part, with four tabs; on the
/// bottom a Pocket `o2` 5 mm deep and a Drill `o3` 7 mm deep, both
/// inside the part.
fn two_sided_plaque(flip: Flip) -> Project {
    with(
        plaque(flip),
        vec![
            Operation::Profile(profile("o1", "i1")),
            Operation::Pocket(pocket("o2")).with_face(Face::Bottom),
            Operation::Drill(drill("o3")).with_face(Face::Bottom),
        ],
    )
}

/// Acceptance 205: a pocket on the bottom of a part profiled from the
/// top lands under the part, mirrored correctly, at its depth from the
/// bottom face. Every cutting move of the bottom program, turned back by
/// hand, has the cutter's centre inside the pocket's rectangle less the
/// cutter's radius, so inside the part; in its own frame it is inside
/// the mirrored rectangle; and its floor is 5 mm below the face that is
/// up, 13 mm above the bed the stock now lies on.
#[test]
fn a_pocket_on_the_bottom_lands_under_the_part() {
    for flip in FLIPS {
        let mut project = two_sided_plaque(flip);
        project.operations.truncate(2);
        let what = flip.describe();
        let (top, bottom, _) = sides_of(&project, ProgramSplit::ProjectDefault);
        assert_eq!((top.len(), bottom.len()), (1, 1), "{what}");
        let cuts: Vec<Point3> = written(&project, &bottom[0])
            .into_iter()
            .filter(|(kind, to, _)| kind.is_cut() && to.z < T - 1e-6)
            .map(|(_, to, _)| to)
            .collect();
        assert!(cuts.len() > 8, "{what}: {} cuts", cuts.len());
        let inset = -TOOL_RADIUS_MM + 1e-3;
        let (a, b) = (
            by_hand(flip, Point::new(POCKET.0, POCKET.1)),
            by_hand(flip, Point::new(POCKET.2, POCKET.3)),
        );
        let mirrored = (a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y));
        for cut in &cuts {
            let back = by_hand(flip, cut.xy());
            assert!(
                within(POCKET, inset, back),
                "{what}: {back:?} is not under the pocket"
            );
            assert!(
                within(PART, 0.0, back),
                "{what}: {back:?} is not under the part"
            );
            assert!(
                within(mirrored, inset, cut.xy()),
                "{what}: {cut:?} in its own frame"
            );
            assert!(
                cut.z >= T - 5.0 - 1e-6,
                "{what}: {cut:?} is below the pocket's floor"
            );
        }
        let floor = cuts.iter().map(|c| c.z).fold(f64::INFINITY, f64::min);
        assert!(
            (floor - (T - 5.0)).abs() < 1e-6,
            "{what}: the floor is at {floor}"
        );
        // The whole of the pocket is reached: its floor's corners, less
        // the cutter.
        let reach = |x: f64, y: f64| {
            cuts.iter().any(|c| {
                let back = by_hand(flip, c.xy());
                (back.x - x).abs() < 1e-3 && (back.y - y).abs() < 1e-3
            })
        };
        assert!(
            reach(POCKET.0 + TOOL_RADIUS_MM, POCKET.1 + TOOL_RADIUS_MM)
                && reach(POCKET.2 - TOOL_RADIUS_MM, POCKET.3 - TOOL_RADIUS_MM),
            "{what}: the pocket's corners are not reached"
        );
        // And the top's Profile is where it was drawn, round the part.
        for (kind, to, _) in written(&project, &top[0]) {
            if kind.is_cut() && to.z < T - 1e-6 {
                assert!(
                    within(PART, TOOL_RADIUS_MM + 1e-3, to.xy())
                        && !within(PART, TOOL_RADIUS_MM - 1e-3, to.xy()),
                    "{what}: the top cuts at {to:?}"
                );
            }
        }
    }
}

/// Which way round `centre` the level cuts of `moves` below `below_mm`
/// run: twice the area they sweep about it, positive counter-clockwise.
fn swept(moves: &[(MotionKind, Point3, Option<Point>)], centre: Point, below_mm: f64) -> f64 {
    moves
        .windows(2)
        .filter(|pair| pair[1].0.is_cut() && pair[0].1.z < below_mm && pair[1].1.z < below_mm)
        .map(|pair| {
            let (a, b) = (pair[0].1.xy(), pair[1].1.xy());
            (a.x - centre.x) * (b.y - centre.y) - (a.y - centre.y) * (b.x - centre.x)
        })
        .sum()
}

/// S30 from first principles, on written programs. The spindle turns
/// clockwise seen from above, whichever face is up. Going clockwise
/// round a part, the cutter has the part on its right, where its edge
/// moves against its travel: a climb cut. So an outside climb Profile
/// runs clockwise round its part in the machine's frame on the top side
/// and on the bottom side alike, and a conventional one counter-
/// clockwise. Seen in project space, through the stock, the bottom's
/// climb cut is the counter-clockwise one: the cut itself is not
/// mirrored, the view of it is.
#[test]
fn climb_on_the_bottom_has_the_stock_on_the_same_hand() {
    let part_centre = Point::new((PART.0 + PART.2) / 2.0, (PART.1 + PART.3) / 2.0);
    for flip in FLIPS {
        for (direction, clockwise) in [
            (CutDirection::Climb, true),
            (CutDirection::Conventional, false),
        ] {
            // 10 mm from the top and 5 from the bottom: a 3 mm web stays
            // between them, so the part is held with no tab (S36).
            let cut = |id: &str| {
                let mut op = profile(id, "i1");
                op.direction = direction;
                op.tabs = None;
                op.depth = Some(Depth::Mm(if id == "o1" { 10.0 } else { 5.0 }));
                op
            };
            let project = with(
                plaque(flip),
                vec![
                    Operation::Profile(cut("o1")),
                    Operation::Profile(cut("o2")).with_face(Face::Bottom),
                ],
            );
            let what = format!("{direction:?}, {}", flip.describe());
            let (top, bottom, _) = sides_of(&project, ProgramSplit::ProjectDefault);
            let top_area = swept(&written(&project, &top[0]), part_centre, T - 1.0);
            let bottom_moves = written(&project, &bottom[0]);
            let in_its_frame = swept(&bottom_moves, by_hand(flip, part_centre), T - 1.0);
            let in_project_space: Vec<_> = bottom_moves
                .iter()
                .map(|(kind, to, centre)| {
                    let back = by_hand(flip, to.xy());
                    (*kind, Point3::new(back.x, back.y, to.z), *centre)
                })
                .collect();
            let seen_through = swept(&in_project_space, part_centre, T - 1.0);
            // Once round a 56.35 × 36.35 mm path sweeps twice its area.
            let once = 2.0 * (50.0 + 6.35) * (30.0 + 6.35);
            let sign = if clockwise { -1.0 } else { 1.0 };
            for (area, sign, which) in [
                (top_area, sign, "the top"),
                (in_its_frame, sign, "the bottom, in the machine's frame"),
                (seen_through, -sign, "the bottom, seen in project space"),
            ] {
                assert!(
                    area * sign > 0.9 * once,
                    "{what}: {which} sweeps {area}, not {}",
                    sign * once
                );
            }
        }
    }
}

/// S30: a climb cut round a disc is written `G2` in the top program and
/// `G2` in the bottom program, each arc about the disc's centre as that
/// side's frame has it; brought back to project space the bottom's arcs
/// are counter-clockwise about the disc where it is drawn.
#[test]
fn an_arc_on_the_bottom_keeps_its_sense_in_its_program_and_swaps_it_in_project_space() {
    for flip in FLIPS {
        // 10 mm from the top and 5 from the bottom: a 3 mm web stays
        // between them, so the disc is held with no tab (S36).
        let cut = |id: &str| {
            let mut op = profile(id, "i6");
            op.tabs = None;
            op.depth = Some(Depth::Mm(if id == "o1" { 10.0 } else { 5.0 }));
            op
        };
        let project = with(
            plaque(flip),
            vec![
                Operation::Profile(cut("o1")),
                Operation::Profile(cut("o2")).with_face(Face::Bottom),
            ],
        );
        let what = flip.describe();
        let (top, bottom, generated) = sides_of(&project, ProgramSplit::ProjectDefault);
        for (program, centre, side) in [
            (&top[0], DISC, "top"),
            (&bottom[0], by_hand(flip, DISC), "bottom"),
        ] {
            let arcs: Vec<_> = written(&project, program)
                .into_iter()
                .filter_map(|(kind, _, centre)| centre.map(|c| (kind, c)))
                .collect();
            assert!(arcs.len() >= 2, "{what}, {side}: {} arcs", arcs.len());
            for (kind, about) in arcs {
                assert_eq!(kind, MotionKind::ArcCw, "{what}, {side}");
                assert!(
                    (about.x - centre.x).hypot(about.y - centre.y) < 1e-3,
                    "{what}, {side}: an arc about {about:?}"
                );
            }
            assert!(program.text.contains("G2 "), "{what}, {side}");
            assert!(!program.text.contains("G3 "), "{what}, {side}");
        }
        let back = dc_job::sides::in_project_space(&project, &generated);
        let bottom_run = back.iter().find(|run| run.face == Face::Bottom).unwrap();
        let mut arcs = 0;
        for mv in &bottom_run.toolpath.moves {
            match mv.kind {
                MoveKind::ArcCcw { centre } => {
                    assert!(
                        (centre.x - DISC.x).hypot(centre.y - DISC.y) < 1e-9,
                        "{what}"
                    );
                    arcs += 1;
                }
                MoveKind::ArcCw { .. } => panic!("{what}: a clockwise arc in project space"),
                _ => {}
            }
        }
        assert!(arcs >= 2, "{what}");
    }
}

/// What slice 25 left to check: where a closed outline's cut starts once
/// the mirror has reversed it. An explicit start names a place of the
/// stock and is kept: from the first vertex as drawn, the bottom side's
/// cut starts at the point of its path nearest that vertex's mirror
/// image, and near a point, nearest that point's. Placed tabs are in
/// definition space and stand at the same places of the part. Only an
/// automatic start is not a place: it follows the outline's first vertex
/// after the mirror has reversed the vertex order, as on any mirrored
/// instance, so on the bottom it is at another corner of the part, and
/// tabs a request spaces from it are at other places. Both are held here
/// so a change is seen.
#[test]
fn a_bottom_profiles_start_and_tabs_are_where_the_part_has_them() {
    // The first point a toolpath cuts at, in its frame.
    let start = |toolpath: &Toolpath| {
        toolpath
            .moves
            .iter()
            .find(|mv| mv.feed_mm_min.is_some())
            .map(|mv| mv.to.xy())
            .expect("a cut")
    };
    // Where the cutter's centre rides over a tab, level at the tab's
    // height above the bed, in the through cut's last pass.
    let tab_places = |toolpath: &Toolpath| -> Vec<Point> {
        let mut places: Vec<Point> = Vec::new();
        let mut last_pass = false;
        for pair in toolpath.moves.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            last_pass |= b.feed_mm_min.is_some() && b.to.z < 1e-6;
            let level = last_pass && (a.to.z - b.to.z).abs() < 1e-9;
            // A tab is 2 mm high: the cutter crosses it level at Z 2.
            if b.feed_mm_min.is_some() && level && (b.to.z - 2.0).abs() < 1e-6 {
                let mid = Point::new((a.to.x + b.to.x) / 2.0, (a.to.y + b.to.y) / 2.0);
                if !places
                    .iter()
                    .any(|p| (p.x - mid.x).hypot(p.y - mid.y) < 1.0)
                {
                    places.push(mid);
                }
            }
        }
        places
    };
    for flip in FLIPS {
        let what = flip.describe();
        let cut = |start: StartAt, placed: bool| {
            let mut op = profile("o1", "i1");
            op.start = start;
            if placed {
                op.tabs = None;
            }
            let mut top = with(plaque(flip), vec![Operation::Profile(op.clone())]);
            let mut bottom = with(
                plaque(flip),
                vec![Operation::Profile(op).with_face(Face::Bottom)],
            );
            if placed {
                let tabs = vec![
                    sample_tab("tab1", 20.0, 0.0),
                    sample_tab("tab2", 50.0, 20.0),
                ];
                top.tabs.clone_from(&tabs);
                bottom.tabs = tabs
                    .into_iter()
                    .map(|tab| PlacedTab {
                        face: Face::Bottom,
                        ..tab
                    })
                    .collect();
            }
            (toolpath_of(&top, "o1"), toolpath_of(&bottom, "o1"))
        };
        let same_place = |top: Point, bottom: Point| {
            let back = by_hand(flip, bottom);
            (back.x - top.x).hypot(back.y - top.y) < 1e-6
        };

        // The first vertex as drawn is the part's corner (10, 12).
        let (top, bottom) = cut(StartAt::FirstVertex, true);
        let corner = Point::new(PART.0, PART.1);
        let d = |p: Point| (p.x - corner.x).hypot(p.y - corner.y);
        assert!(
            d(start(&top)) < TOOL_RADIUS_MM + 1e-6,
            "{what}: {:?}",
            start(&top)
        );
        assert!(
            same_place(start(&top), start(&bottom)),
            "{what}: first vertex"
        );
        // Placed tabs: the same two places of the part from either side.
        let (top_tabs, bottom_tabs) = (tab_places(&top), tab_places(&bottom));
        assert_eq!(top_tabs.len(), 2, "{what}: {top_tabs:?}");
        assert_eq!(bottom_tabs.len(), 2, "{what}: {bottom_tabs:?}");
        for tab in &top_tabs {
            assert!(
                bottom_tabs.iter().any(|b| {
                    let back = by_hand(flip, *b);
                    (back.x - tab.x).hypot(back.y - tab.y) < 1e-6
                }),
                "{what}: the tab at {tab:?} is not left by the bottom"
            );
        }

        let near = StartAt::Near {
            x_mm: 60.0,
            y_mm: 30.0,
        };
        let (top, bottom) = cut(near, true);
        assert!(
            (start(&top).y - 30.0).abs() < 1e-6,
            "{what}: {:?}",
            start(&top)
        );
        assert!(
            same_place(start(&top), start(&bottom)),
            "{what}: near a point"
        );

        // Automatic: not the same place, and four requested tabs each.
        let (top, bottom) = cut(StartAt::Auto, false);
        assert!(
            !same_place(start(&top), start(&bottom)),
            "{what}: an automatic start moved"
        );
        assert_eq!(tab_places(&top).len(), 4, "{what}");
        assert_eq!(tab_places(&bottom).len(), 4, "{what}");
    }
}

/// The emitted moves of a two-sided plaque on three post-processors and
/// both flips, with one program a side and with one a tool run: a
/// through Profile with tabs on the top, a Pocket and a Drill on the
/// bottom.
///
/// - S28: every program is of one side, says so, and holds that side's
///   operations alone, in cut order: the top's, then the bottom's.
/// - Every bottom move is within the stock as it lies: in X and Y inside
///   its rectangle by the cutter's radius while cutting, in Z never
///   below the bed, and at or above safe Z while crossing.
/// - The holes, mapped back by hand, are the drawn circle's centre: to
///   10⁻⁹ mm as generated, and to the program's last digit as written.
/// - Climb stays climb: the pocket's wall pass runs counter-clockwise
///   inside its pocket in the machine's frame, as a climb cut inside a
///   wall does on any project.
#[test]
fn the_bottom_program_cuts_the_stock_as_it_lies_on_three_posts() {
    for flip in FLIPS {
        for post in ["grbl", "linuxcnc", "mach3"] {
            for split in [ProgramSplit::ProjectDefault, ProgramSplit::ProgramPerTool] {
                let mut project = two_sided_plaque(flip);
                project.post_processor = PostProcessorRef::latest(post).expect("bundled");
                let what = format!("{post}, {}, {split:?}", flip.describe());
                let built = dc_job::build(&project, split, DATE);
                assert!(
                    !built.findings.has_errors(),
                    "{what}: {:?}",
                    built.findings.errors
                );
                let generated = built.generated.clone().unwrap();
                // S28: the top's program, then the bottom's.
                let faces: Vec<Option<Face>> = built.programs.iter().map(|p| p.face).collect();
                assert_eq!(faces, [Some(Face::Top), Some(Face::Bottom)], "{what}");
                let names = dc_job::program_names(&project, "plaque", &built.programs);
                let ext = &built.programs[0].extension;
                assert_eq!(
                    names,
                    [
                        format!("plaque-top-1-T1.{ext}"),
                        format!("plaque-bottom-1-T1.{ext}")
                    ],
                    "{what}"
                );
                let (top, bottom) = (&built.programs[0], &built.programs[1]);
                let operations = |program: &Program| -> Vec<String> {
                    program
                        .text
                        .lines()
                        .filter_map(|line| line.split_once("Operation ").map(|(_, rest)| rest))
                        .filter_map(|rest| rest.split_once(": "))
                        .map(|(_, name)| name.trim_end_matches([' ', ')']).to_owned())
                        .collect()
                };
                assert_eq!(operations(top), ["Cut out"], "{what}");
                assert_eq!(operations(bottom), ["Pocket", "Drill"], "{what}");
                assert!(top.text.contains("Side 1 of 2: top"), "{what}");
                assert!(!top.text.contains("bottom"), "{what}");
                assert!(bottom.text.contains("Side 2 of 2: bottom"), "{what}");
                assert!(
                    bottom
                        .text
                        .contains(&format!("Stock turned over {}", flip.describe())),
                    "{what}"
                );

                // The bottom's moves, in the frame of the stock as it lies.
                let moves = written(&project, bottom);
                assert!(moves.len() > 20, "{what}");
                let safe_z = T + 5.0;
                let mut before: Option<Point3> = None;
                for (kind, to, _) in &moves {
                    assert!(to.z >= -1e-6, "{what}: {to:?} is below the bed");
                    assert!(to.z <= safe_z + 1e-6, "{what}: {to:?}");
                    if kind.is_cut() {
                        assert!(
                            within((0.0, 0.0, W, H), -TOOL_RADIUS_MM, to.xy()),
                            "{what}: {to:?} cuts off the stock"
                        );
                        assert!(
                            to.z >= T - 7.0 - 1e-6,
                            "{what}: {to:?} is below the deepest cut"
                        );
                    } else if let Some(from) = before
                        && (from.x - to.x).hypot(from.y - to.y) > 1e-6
                    {
                        assert!(
                            to.z >= safe_z - 1e-6 && from.z >= safe_z - 1e-6,
                            "{what}: crossing from {from:?} to {to:?} below safe Z"
                        );
                    }
                    before = Some(*to);
                }
                // The hole: generated, then written.
                let back = dc_job::sides::in_project_space(&project, &generated);
                let drilled = back
                    .iter()
                    .find(|run| run.op.id().as_str() == "o3")
                    .unwrap();
                let plunges: Vec<Point3> = drilled
                    .toolpath
                    .moves
                    .iter()
                    .filter(|mv| mv.feed_mm_min.is_some())
                    .map(|mv| mv.to)
                    .collect();
                assert!(!plunges.is_empty(), "{what}");
                for at in &plunges {
                    assert!(
                        (at.x - HOLE.x).hypot(at.y - HOLE.y) < 1e-9,
                        "{what}: {at:?}"
                    );
                    // Brought back, a cut 7 mm down from the bottom face
                    // ends 7 mm above the project's bed.
                    assert!(at.z <= 7.0 + 1e-9 && at.z >= -1e-9, "{what}: {at:?}");
                }
                let mirror = by_hand(flip, HOLE);
                assert!(
                    moves.iter().any(|(kind, to, _)| *kind == MotionKind::Linear
                        && (to.x - mirror.x).hypot(to.y - mirror.y) < 1e-3
                        && (to.z - (T - 7.0)).abs() < 1e-3),
                    "{what}: no plunge at {mirror:?}"
                );
                // Climb inside a wall is counter-clockwise, on either
                // face: the pocket's cuts at its floor, about its centre.
                let pocket_centre = by_hand(
                    flip,
                    Point::new((POCKET.0 + POCKET.2) / 2.0, (POCKET.1 + POCKET.3) / 2.0),
                );
                let pocket_moves: Vec<_> = moves
                    .iter()
                    .copied()
                    .filter(|(_, to, _)| (to.z - (T - 5.0)).abs() < 1e-6)
                    .collect();
                assert!(swept(&pocket_moves, pocket_centre, T - 4.0) > 0.0, "{what}");

                // The top's, as any project's.
                for (kind, to, _) in written(&project, top) {
                    if kind.is_cut() {
                        assert!(within((0.0, 0.0, W, H), -TOOL_RADIUS_MM, to.xy()), "{what}");
                    }
                    assert!(to.z >= -1e-6, "{what}: {to:?}");
                }
            }
        }
    }
}

/// S28 on six post-processors: every program of a two-sided project
/// names its side and how the stock lies, in the two lines the design
/// gives, once each, after the header's own comment lines and before any
/// motion; and a one-sided project's program has neither line.
#[test]
fn every_header_names_its_side_on_six_posts() {
    for post in POSTS {
        for flip in FLIPS {
            let mut project = two_sided_plaque(flip);
            project.post_processor = PostProcessorRef::latest(post).expect("bundled");
            let (top, bottom, _) = sides_of(&project, ProgramSplit::ProjectDefault);
            let turned = format!("Stock turned over {}", flip.describe());
            let (open, close) = if post == "grbl" {
                ("; ", "")
            } else {
                ("( ", " )")
            };
            for (program, lines) in [
                (
                    &top[0],
                    ["Side 1 of 2: top", "Stock as set up, top face up"],
                ),
                (&bottom[0], ["Side 2 of 2: bottom", turned.as_str()]),
            ] {
                let what = format!("{post}, {}", flip.describe());
                let text: Vec<&str> = program.text.lines().collect();
                let first_motion = text
                    .iter()
                    .position(|line| line.contains("G0 ") || line.contains("G1 "))
                    .expect("motion");
                let mut at = Vec::new();
                for line in lines {
                    let comment = format!("{open}{line}{close}");
                    let found: Vec<usize> = text
                        .iter()
                        .enumerate()
                        .filter(|(_, written)| written.ends_with(&comment))
                        .map(|(k, _)| k)
                        .collect();
                    assert_eq!(found.len(), 1, "{what}: `{comment}` in\n{}", program.text);
                    at.push(found[0]);
                }
                assert_eq!(at[1], at[0] + 1, "{what}");
                assert!(at[1] < first_motion, "{what}");
                assert!(
                    text[at[0] - 1].contains("Generated by DreamCarve"),
                    "{what}: after the header's last comment, not `{}`",
                    text[at[0] - 1]
                );
                assert!(program.text.is_ascii(), "{what}");
            }
            let mut one = project.clone();
            one.stock.sides = Sides::One;
            one.operations.truncate(1);
            let built = dc_job::build(&one, ProgramSplit::ProjectDefault, DATE);
            let [program] = built.programs.as_slice() else {
                panic!("{post}: one program");
            };
            assert_eq!(program.face, None);
            assert!(
                !program.text.contains("Side ") && !program.text.contains("Stock "),
                "{post}"
            );
        }
    }
}

/// Acceptance 204's first half and S28, on six post-processors, both
/// splits and both flips: no file holds moves of both sides. Each
/// program's cutting moves are, move for move, those of one side's runs
/// and of no run of the other; a side's tool runs are divided within the
/// side, and no tool run joins the last of the top to the first of the
/// bottom though they share a tool.
#[test]
fn no_program_holds_two_sides() {
    for post in POSTS {
        for flip in FLIPS {
            let mut project = with(
                plaque(flip),
                vec![
                    Operation::Profile(profile("o1", "i1")),
                    Operation::Drill(drill("o2")),
                    Operation::Pocket(pocket("o3")).with_face(Face::Bottom),
                    Operation::Bore(bore("o4")).with_face(Face::Bottom),
                ],
            );
            project.post_processor = PostProcessorRef::latest(post).expect("bundled");
            let splits = if post == "grblhal" {
                vec![ProgramSplit::ProgramPerTool, ProgramSplit::OneProgram]
            } else {
                vec![ProgramSplit::ProgramPerTool, ProgramSplit::ProjectDefault]
            };
            for split in splits {
                let what = format!("{post}, {}, {split:?}", flip.describe());
                let (top, bottom, generated) = sides_of(&project, split);
                // One tool throughout: one program a side, never one in all.
                assert_eq!((top.len(), bottom.len()), (1, 1), "{what}");
                for (program, face) in [(&top[0], Face::Top), (&bottom[0], Face::Bottom)] {
                    // Where the runs of a side cut, as generated.
                    let cuts_of = |of: Face| -> std::collections::BTreeSet<(i64, i64, i64)> {
                        generated
                            .iter()
                            .filter(|run| run.face == of)
                            .flat_map(|run| &run.toolpath.moves)
                            .filter(|mv| mv.feed_mm_min.is_some() && mv.to.z < T - 1e-6)
                            .map(|mv| key(mv.to))
                            .collect()
                    };
                    let (own, other) = (cuts_of(face), cuts_of(face.other()));
                    let wrote: Vec<(i64, i64, i64)> = written(&project, program)
                        .into_iter()
                        .filter(|(kind, to, _)| kind.is_cut() && to.z < T - 1e-6)
                        .map(|(_, to, _)| key(to))
                        .collect();
                    assert!(wrote.len() > 10, "{what}");
                    // The cuts the program makes end where the runs of
                    // its own side end theirs, but for the points an arc
                    // is divided at when it is written.
                    let held = wrote.iter().filter(|at| own.contains(at)).count();
                    assert!(
                        held * 4 > wrote.len() * 3,
                        "{what}: {held} of the {} program's {} cuts are its side's",
                        face.as_str(),
                        wrote.len()
                    );
                    // And it is not the other side's: a point of the
                    // other side's runs is met only where the two paths
                    // happen to cross in their frames.
                    let shared = wrote.iter().filter(|at| other.contains(at)).count();
                    assert!(
                        shared * 4 < wrote.len(),
                        "{what}: {shared} of the {} program's {} cuts are the other side's",
                        face.as_str(),
                        wrote.len()
                    );
                    // Each of its own side's operations is in it.
                    for run in generated.iter().filter(|run| run.face == face) {
                        let name = run.op.name();
                        assert!(program.text.contains(name), "{what}: no {name}");
                    }
                    for run in generated.iter().filter(|run| run.face != face) {
                        let name = run.op.name();
                        assert!(
                            !program.text.contains(name),
                            "{what}: {name} of the other side"
                        );
                    }
                }
            }
        }
    }
}

/// A point to a hundredth of a millimetre, to look a written point up
/// among generated ones.
fn key(p: Point3) -> (i64, i64, i64) {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a test's rounding of small numbers"
    )]
    let q = |v: f64| (v * 100.0).round() as i64;
    (q(p.x), q(p.y), q(p.z))
}

/// Tool runs are dropped a side (the rule of 2026-12-06): a side whose
/// operations cut nothing has no program, the other side's is written,
/// and its file is still named after its side; when neither cuts, there
/// is the one error and no program.
#[test]
fn a_side_that_cuts_nothing_has_no_program() {
    // A pocket too small for the cutter cuts nothing.
    let no_room = |id: &str| {
        let mut op = pocket(id);
        op.targets = vec![InstanceId::new("i5")];
        op
    };
    for flip in FLIPS {
        let project = with(
            plaque(flip),
            vec![
                Operation::Pocket(no_room("o1")),
                Operation::Pocket(pocket("o2")).with_face(Face::Bottom),
            ],
        );
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(!built.findings.has_errors(), "{:?}", built.findings.errors);
        let faces: Vec<Option<Face>> = built.programs.iter().map(|p| p.face).collect();
        assert_eq!(faces, [Some(Face::Bottom)]);
        assert_eq!(
            dc_job::program_names(&project, "plaque", &built.programs),
            ["plaque-bottom-1-T1.nc"]
        );
        let generated = built.generated.unwrap();
        assert_eq!(
            dc_job::summary::left_out(&project, &generated),
            ["o1 `Pocket` cuts nothing and is left out"]
        );

        let neither = with(
            plaque(flip),
            vec![
                Operation::Pocket(no_room("o1")),
                Operation::Pocket(no_room("o2")).with_face(Face::Bottom),
            ],
        );
        let built = dc_job::build(&neither, ProgramSplit::ProjectDefault, DATE);
        assert!(built.programs.is_empty());
        let errors: Vec<&str> = built
            .findings
            .errors
            .iter()
            .map(|f| f.message.as_str())
            .collect();
        assert_eq!(errors, [dc_job::ExportError::NothingCut.to_string()]);
    }
}

/// What is still refused, each by its typed error, with nothing written
/// for either side: a Photo V-Carve on the bottom (a picture has no
/// mirrored form), and a rest Pocket whose Pocket is cut from the other
/// side. (A model's tabs are no longer a refusal:
/// `surfaces::the_two_sided_fixture_exports_with_its_tabs_standing`.)
#[test]
fn what_a_two_sided_project_still_refuses() {
    // A Photo V-Carve on the bottom side, for a caller that skipped
    // validation, which refuses it first (`photo_on_bottom_side`).
    let mut photo = dc_project::test_support::photo_project();
    photo.stock.sides = Sides::Two {
        flip: Flip::LeftToRight,
    };
    photo.operations = photo
        .operations
        .into_iter()
        .map(|op| match op {
            Operation::PhotoVCarve(_) => op.with_face(Face::Bottom),
            other => other,
        })
        .collect();
    assert!(
        dc_job::validation(&photo)
            .errors
            .iter()
            .any(|f| f.message.contains("Photo V-Carve"))
    );
    let generated = dc_job::generate_operation(&photo, &OperationId::new("o8"));
    assert!(generated.runs.is_empty());
    assert_eq!(
        generated.findings.errors[0].message,
        "operation `o8` is a Photo V-Carve on the bottom side, which is not cut: a picture has no mirrored form; move it to the top side"
    );

    // A rest Pocket across the faces, named.
    let mut rest = pocket("o2");
    rest.rest_of = Some(OperationId::new("o1"));
    let project = with(
        plaque(Flip::FrontToBack),
        vec![
            Operation::Pocket(pocket("o1")),
            Operation::Pocket(rest).with_face(Face::Bottom),
        ],
    );
    let generated = dc_job::generate_operation(&project, &OperationId::new("o2"));
    assert!(generated.runs.is_empty());
    assert_eq!(
        generated.findings.errors[0].message,
        "operation `o2` rests on `o1`, which is cut from the top side; a rest Pocket and the Pocket it rests on are cut from one side"
    );
}

/// What the operator is told (functional 157 and 168): the programs in
/// the order they are run, by side, the turn between the sides where it
/// is made, and before the bottom side's first program only Z zero to
/// set again. Every operation's line says its side, in cut order.
#[test]
fn the_report_says_when_to_turn_the_stock_over() {
    use dc_job::report::{Written, export_report};
    for flip in FLIPS {
        // Listed bottom first: the cut order is still the top's first.
        let mut project = two_sided_plaque(flip);
        project.operations.rotate_left(1);
        let built = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
        assert!(!built.findings.has_errors(), "{:?}", built.findings.errors);
        let generated = built.generated.unwrap();
        let names = dc_job::program_names(&project, "plaque", &built.programs);
        let estimates = dc_job::Estimates::new(&project, &built.programs, Default::default());
        let written = Written {
            programs: &built.programs,
            outputs: &names,
            split: ProgramSplit::ProjectDefault,
            generated: &generated,
            preview: None,
            switched: &[],
        };
        let report = export_report(&project, &written, &estimates);
        let turn = format!(
            "Turn the stock over, {}, and put it back in the same place. Keep X and Y zero; set Z zero again.",
            flip.describe()
        );
        assert_eq!(
            dc_job::summary::turn_instruction(&project),
            Some(turn.clone())
        );
        let expected = [
            "Wrote 2 programs; run them in this order:".to_owned(),
            "Top side, the stock as set up, 100.000 mm × 60.000 mm × 18.000 mm:".to_owned(),
            "  1. plaque-top-1-T1.nc  Before you start: fit T1 6.35 mm upcut and set work zero (X, Y and Z) with it.".to_owned(),
            turn,
            format!(
                "Bottom side, the stock turned over {}, 100.000 mm × 60.000 mm × 18.000 mm:",
                flip.describe()
            ),
            "  1. plaque-bottom-1-T1.nc  Before you start: fit T1 6.35 mm upcut and set Z zero with it. Keep X and Y zero.".to_owned(),
        ];
        assert_eq!(report[..expected.len()], expected, "{report:#?}");
        let operations: Vec<&String> = report
            .iter()
            .filter(|line| line.starts_with("  o"))
            .collect();
        assert_eq!(operations.len(), 3, "{report:#?}");
        assert!(operations[0].starts_with("  o1 ") && operations[0].ends_with(", top side"));
        assert!(
            operations[1].starts_with("  o2 ")
                && operations[1].ends_with("5.000 mm deep, bottom side")
        );
        assert!(operations[2].starts_with("  o3 ") && operations[2].ends_with(", bottom side"));
        // The rows the window lists: one a program, each first of its side.
        let (rows, _) = dc_job::summarize(
            &project,
            &generated,
            built.programs.clone(),
            ProgramSplit::ProjectDefault,
            &Default::default(),
        );
        let before: Vec<&str> = rows.iter().map(|row| row.before.as_str()).collect();
        assert_eq!(
            before,
            [
                "fit T1 6.35 mm upcut and set work zero (X, Y and Z) with it.",
                "fit T1 6.35 mm upcut and set Z zero with it. Keep X and Y zero."
            ]
        );
        let cut: Vec<Vec<&str>> = rows
            .iter()
            .map(|row| row.operations.iter().map(OperationId::as_str).collect())
            .collect();
        assert_eq!(cut, [vec!["o1"], vec!["o2", "o3"]]);
        // Where the bottom program cuts, in project space: under the part.
        let extents = dc_job::project_extents(&project, &rows[1]).expect("extents");
        assert!(
            within(PART, 1e-6, extents.centre.min) && within(PART, 1e-6, extents.centre.max),
            "{:?}",
            extents.centre
        );
    }
    assert_eq!(dc_job::summary::turn_instruction(&sample_project()), None);
}

/// `export --side` (functional 168): one side's programs and runs, with
/// everything built and checked. A side that cuts nothing is an error,
/// and so is naming a side of a project that has one.
#[test]
fn one_sides_programs_alone() {
    let project = two_sided_plaque(Flip::LeftToRight);
    let all = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE);
    for (face, name, ops) in [
        (Face::Top, "plaque-top-1-T1.nc", vec!["o1"]),
        (Face::Bottom, "plaque-bottom-1-T1.nc", vec!["o2", "o3"]),
    ] {
        let built = dc_job::build_setup(
            &project,
            ProgramSplit::ProjectDefault,
            DATE,
            None,
            Some(face),
        );
        assert!(!built.findings.has_errors(), "{:?}", built.findings.errors);
        assert_eq!(
            dc_job::program_names(&project, "plaque", &built.programs),
            [name]
        );
        let whole = all.programs.iter().find(|p| p.face == Some(face)).unwrap();
        assert_eq!(
            built.programs.as_slice(),
            std::slice::from_ref(whole),
            "the same bytes as in the whole export"
        );
        let generated = built.generated.unwrap();
        let cut: Vec<&str> = generated.iter().map(|run| run.op.id().as_str()).collect();
        assert_eq!(cut, ops);
    }
    // The other side's error stops this side's files too.
    let mut broken = project.clone();
    if let Operation::Pocket(pocket) = &mut broken.operations[1] {
        pocket.rest_of = Some(OperationId::new("o1"));
    }
    let built = dc_job::build_setup(
        &broken,
        ProgramSplit::ProjectDefault,
        DATE,
        None,
        Some(Face::Top),
    );
    assert!(built.programs.is_empty() && built.findings.has_errors());

    let mut top_only = project.clone();
    top_only.operations.truncate(1);
    let built = dc_job::build_setup(
        &top_only,
        ProgramSplit::ProjectDefault,
        DATE,
        None,
        Some(Face::Bottom),
    );
    assert!(built.programs.is_empty());
    assert_eq!(
        built.findings.errors[0].message,
        "nothing is cut on the bottom side"
    );

    let mut one = top_only;
    one.stock.sides = Sides::One;
    let built = dc_job::build_setup(
        &one,
        ProgramSplit::ProjectDefault,
        DATE,
        None,
        Some(Face::Top),
    );
    assert!(built.programs.is_empty());
    assert_eq!(
        built.findings.errors[0].message,
        "the project is cut from one side, so there is no side to choose: leave --side out"
    );
}

/// The runs brought back to project space, for a picture of the whole
/// job: in the flat picture a bottom run is drawn where it cuts in the
/// stock seen from the top, its heights as cut; for the 3D view its
/// heights are the project's too, a cut from the bottom face rising from
/// the bed. The top's runs, and a one-sided project's, are not copied.
/// And the stock from both faces is not simulated yet: the plan refuses
/// by name, so a bottom run is never cut into the top face.
#[test]
fn the_bottom_runs_come_back_to_where_they_cut() {
    for flip in FLIPS {
        let project = two_sided_plaque(flip);
        let generated = dc_job::build(&project, ProgramSplit::ProjectDefault, DATE)
            .generated
            .unwrap();
        let flat = dc_job::sides::seen_from_the_top(&project, &generated);
        let solid = dc_job::sides::in_project_space(&project, &generated);
        assert_eq!(flat[0], generated[0]);
        assert_eq!(solid[0], generated[0]);
        let inset = -TOOL_RADIUS_MM + 1e-6;
        let mut cuts = 0;
        for ((cut, flat), solid) in generated[1]
            .toolpath
            .moves
            .iter()
            .zip(&flat[1].toolpath.moves)
            .zip(&solid[1].toolpath.moves)
        {
            assert_eq!(flat.to.z, cut.to.z);
            assert!((solid.to.z - (T - cut.to.z)).abs() < 1e-12);
            assert_eq!(flat.to.xy(), solid.to.xy());
            let back = by_hand(flip, cut.to.xy());
            assert!((flat.to.x - back.x).hypot(flat.to.y - back.y) < 1e-9);
            if cut.feed_mm_min.is_some() {
                assert!(within(POCKET, inset, flat.to.xy()), "{:?}", flat.to);
                cuts += 1;
            }
        }
        assert!(cuts > 8);
        // The picture draws the pocket's run inside the pocket's shape.
        let svg = dc_job::preview::render_generated(&project, &generated);
        let unmapped: Vec<dc_job::preview::Run<'_>> = generated.iter().map(Into::into).collect();
        assert_ne!(svg, dc_job::preview::render(&project, &unmapped));
        let mapped: Vec<dc_job::preview::Run<'_>> = flat.iter().map(Into::into).collect();
        assert_eq!(svg, dc_job::preview::render(&project, &mapped));
    }
    let one = sample_project();
    let generated = dc_job::build(&one, ProgramSplit::ProjectDefault, DATE)
        .generated
        .unwrap();
    assert!(matches!(
        dc_job::sides::in_project_space(&one, &generated),
        std::borrow::Cow::Borrowed(_)
    ));
    assert!(dc_job::simulate::plan(&one, &generated, &Default::default()).is_ok());
}

/// Open question 15: a floor cleared from the other face clears nothing
/// above this one. A top-side Pocket over a V-Carve's shape is that
/// V-Carve's cleared start plane when the V-Carve is on the top, and is
/// not when the V-Carve is cut from the bottom, in the project as drawn
/// as in the bottom side's view.
#[test]
fn a_floor_cleared_from_the_other_side_clears_nothing() {
    let carve = |face: Face| {
        let mut carve = targeting(sample_v_carve(), "o2", "i3", |op, id, targets| {
            op.id = id;
            op.targets = targets;
        });
        carve.start_depth_mm = 5.0;
        Operation::VCarve(carve).with_face(face)
    };
    let project = |face: Face| {
        with(
            plaque(Flip::LeftToRight),
            vec![Operation::Pocket(pocket("o1")), carve(face)],
        )
    };
    let top = project(Face::Top);
    let cleared = dc_project::cleared_start_plane(&top, &top.operations[1]);
    assert_eq!(cleared.map(|plane| plane.by.id().as_str()), Some("o1"));
    let across = project(Face::Bottom);
    assert!(dc_project::cleared_start_plane(&across, &across.operations[1]).is_none());
    let view = across.on_side(Face::Bottom).unwrap();
    assert!(dc_project::cleared_start_plane(&view, &view.operations[0]).is_none());
}

/// The carve facts `check` and `export` print for an Inlay on the bottom
/// side (slice 26's unverified item): its female's and its male's, each
/// the facts of the same Inlay on the top of the drawing mirrored by
/// hand, word for word, for both flips. Depths, floor ridges, the band's
/// drawn edge and the cut-out read the operation's own side, not the
/// unturned project.
#[test]
fn a_bottom_inlays_carve_facts_are_the_mirrored_drawings() {
    for flip in FLIPS {
        let mut inlay = targeting(sample_inlay(), "k", "i5", |op, id, targets| {
            op.id = id;
            op.targets = targets;
        });
        inlay.plug_depth_mm = Some(0.9);
        inlay.male_board.thickness_mm = Some(8.0);
        let bottom = with(
            plaque(flip),
            vec![Operation::Inlay(inlay).with_face(Face::Bottom)],
        );
        let by_hand = mirrored_by_hand(&bottom);
        let facts = |project: &Project| {
            let runs = runs_of(project, "k");
            dc_job::summary::format_carves(&dc_job::carve_facts(project, &runs))
        };
        let (got, want) = (facts(&bottom), facts(&by_hand));
        assert!(
            want.len() >= 2,
            "{}: the female's and the male's: {want:?}",
            flip.describe()
        );
        assert_eq!(got, want, "{}", flip.describe());
    }
}

/// The passes of `toolpath`, an open path's Profile with no tab and no
/// lead: each pass is one run of cutting moves at one Z with some
/// travel in plan, and is given by where it starts in plan and its Z.
fn passes_of(toolpath: &Toolpath) -> Vec<(Point, f64)> {
    let mut passes: Vec<(Point, f64)> = Vec::new();
    let mut in_pass = false;
    for pair in toolpath.moves.windows(2) {
        let (from, mv) = (pair[0].to, pair[1]);
        let level = mv.feed_mm_min.is_some()
            && (mv.to.z - from.z).abs() <= 1e-9
            && from.xy().distance_to(mv.to.xy()) > 1e-9;
        if level && !in_pass {
            passes.push((from.xy(), from.z));
        }
        in_pass = level;
    }
    passes
}

/// Holds `on`, the passes of an open path cut with *Alternate
/// direction*, to `off`, the same Profile's without: as many, at the
/// same depths, each starting at the end the one before ended (so at
/// alternate ends), the last where every pass of `off` starts: in the
/// Direction.
fn assert_alternates(on: &[(Point, f64)], off: &[(Point, f64)], what: &str) {
    assert_eq!(on.len(), off.len(), "{what}: {on:?} {off:?}");
    assert!(on.len() >= 2, "{what}: {on:?}");
    let way = off[0].0;
    assert!(
        off.iter().all(|(p, _)| p.distance_to(way) <= 1e-6),
        "{what}: without it every pass starts at one end: {off:?}"
    );
    for (k, ((p, z), (_, z_off))) in on.iter().zip(off).enumerate() {
        assert!((z - z_off).abs() <= 1e-9, "{what}: pass {k} at {z}");
        let from_last = on.len() - 1 - k;
        let at_way = p.distance_to(way) <= 1e-6;
        assert_eq!(
            at_way,
            from_last.is_multiple_of(2),
            "{what}: pass {k} of {on:?}"
        );
    }
}

/// An open-path Profile `k` of `i4` cut `side`, Climb, `depth` with a
/// through-cut allowance of 0.5 mm, 4 mm a pass, *Alternate direction*
/// as `alternate`, no tab.
fn alternating(side: Side, depth: Depth, alternate: bool) -> dc_project::ProfileOp {
    let mut op = profile("k", "i4");
    op.side = side;
    op.direction = CutDirection::Climb;
    op.tabs = None;
    op.depth = Some(depth);
    op.step_down_mm = Some(4.0);
    op.through_cut_allowance_mm = 0.5;
    op.alternate_direction = alternate;
    op
}

/// Acceptance 233 from the bottom (both-ways addendum, capability 203,
/// S30): an open path's Profile with *Alternate direction*, Left, Right
/// and On line, in three passes, cut on the bottom side is the top-side
/// Profile of the drawing mirrored by hand, move for move, for both
/// flips; and that Profile's passes alternate, the last in Direction.
#[test]
fn alternate_bottom_side_mirrors_top() {
    for flip in FLIPS {
        for side in [Side::Left, Side::Right, Side::OnLine] {
            let what = format!("{side:?}, {}", flip.describe());
            let mut op = alternating(side, Depth::Mm(6.0), true);
            op.step_down_mm = Some(2.0);
            let bottom = with(
                plaque(flip),
                vec![Operation::Profile(op.clone()).with_face(Face::Bottom)],
            );
            let by_hand = mirrored_by_hand(&bottom);
            let (got, want) = (toolpath_of(&bottom, "k"), toolpath_of(&by_hand, "k"));
            assert_same_moves(&got, &want, 1e-6, &what);
            let off = with(
                by_hand.clone(),
                vec![Operation::Profile(dc_project::ProfileOp {
                    alternate_direction: false,
                    ..op
                })],
            );
            let (on, off) = (passes_of(&want), passes_of(&toolpath_of(&off, "k")));
            assert_eq!(on.len(), 3, "{what}");
            assert_alternates(&on, &off, &what);
        }
    }
}

/// The joined v0.7.1 (twins and through with both ways): an alternating
/// open path cut Through, Leave 6 mm and To the middle, from either
/// face, makes as many passes as the resolved depth asks at its step
/// down, the deepest at the resolved depth, back and forth with the
/// last in the Direction.
#[test]
fn alternate_follows_a_depth_from_the_stock() {
    let flip = Flip::LeftToRight;
    for depth in [
        Depth::Through,
        Depth::Leave { leave_mm: 6.0 },
        Depth::Middle,
    ] {
        for face in [Face::Top, Face::Bottom] {
            let what = format!("{depth:?} from the {face:?}");
            let project = plaque(flip);
            let resolved_mm = project
                .stock
                .resolve_depth_mm(Some(depth), 0.5)
                .expect("resolves");
            let on = with(
                project.clone(),
                vec![Operation::Profile(alternating(Side::Left, depth, true)).with_face(face)],
            );
            let off = with(
                project,
                vec![Operation::Profile(alternating(Side::Left, depth, false)).with_face(face)],
            );
            let (on, off) = (
                passes_of(&toolpath_of(&on, "k")),
                passes_of(&toolpath_of(&off, "k")),
            );
            let want = (resolved_mm / 4.0 - 1e-9).ceil();
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let want = want as usize;
            assert_eq!(on.len(), want, "{what}: {on:?}");
            let deepest = on.iter().map(|(_, z)| *z).fold(f64::INFINITY, f64::min);
            assert!(
                (deepest - (T - resolved_mm)).abs() <= 1e-9,
                "{what}: the deepest pass at {deepest}"
            );
            assert_alternates(&on, &off, &what);
        }
    }
}

/// The joined v0.7.1: *Alternate direction* is a shared setting of a
/// Profile's twin (twins design addendum, "Twins: shared and own"), so
/// the twin made by *Copy to the other side* alternates too, its side
/// Left made Right; from below its passes run back and forth with the
/// last in the Direction, as the side's view sees it.
#[test]
fn a_twin_of_an_alternating_profile_alternates_from_below() {
    let mut op = alternating(Side::Left, Depth::Mm(6.0), true);
    op.step_down_mm = Some(2.0);
    let project = with(plaque(Flip::LeftToRight), vec![Operation::Profile(op)]);
    let (twinned, twin) =
        dc_job::twins::copy_to_other_side(&project, &OperationId::new("k"), true).unwrap();
    let Some(Operation::Profile(made)) = twinned.operations.iter().find(|o| o.id() == &twin) else {
        panic!("the twin is a Profile");
    };
    assert_eq!(made.face, Face::Bottom);
    assert!(made.alternate_direction, "shared, so copied");
    assert_eq!(made.side, Side::Right, "an open path's side swaps");
    let off = {
        let mut project = twinned.clone();
        for o in &mut project.operations {
            if let Operation::Profile(p) = o {
                p.alternate_direction = false;
            }
        }
        project
    };
    let on = passes_of(&toolpath_of(&twinned, twin.as_str()));
    let off = passes_of(&toolpath_of(&off, twin.as_str()));
    assert_eq!(on.len(), 3);
    assert_alternates(&on, &off, "the twin");
}
